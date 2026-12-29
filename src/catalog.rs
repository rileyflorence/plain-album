use crate::media::{self, Info};
use anyhow::{Context, Result, bail, ensure};
use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::{Number, Value, json};
use std::{
    collections::HashMap,
    fs,
    ops::{Deref, DerefMut},
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};

pub type Shared = Arc<Catalog>;

pub trait ConnRef {
    fn as_conn(&self) -> &Connection;
}
impl ConnRef for Connection {
    #[inline]
    fn as_conn(&self) -> &Connection {
        self
    }
}
impl ConnRef for DbConn {
    #[inline]
    fn as_conn(&self) -> &Connection {
        self
    }
}
impl ConnRef for rusqlite::Transaction<'_> {
    #[inline]
    fn as_conn(&self) -> &Connection {
        self
    }
}

pub struct DbConn {
    conn: Option<Connection>,
    pool: Arc<Mutex<Vec<Connection>>>,
}
impl Deref for DbConn {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        self.conn.as_ref().unwrap()
    }
}
impl DerefMut for DbConn {
    fn deref_mut(&mut self) -> &mut Connection {
        self.conn.as_mut().unwrap()
    }
}
impl Drop for DbConn {
    fn drop(&mut self) {
        if let Some(conn) = self.conn.take() {
            if !conn.is_autocommit() {
                let _ = conn.execute_batch("ROLLBACK");
            }
            if let Ok(mut pool) = self.pool.lock()
                && pool.len() < 16
            {
                pool.push(conn);
            }
        }
    }
}

struct PreviewCacheInner {
    entries: HashMap<PathBuf, (Arc<Vec<u8>>, u64)>,
    total_bytes: usize,
    clock: u64,
}
pub struct PreviewCache {
    max_bytes: usize,
    inner: Mutex<PreviewCacheInner>,
}
impl PreviewCache {
    pub fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes,
            inner: Mutex::new(PreviewCacheInner {
                entries: HashMap::new(),
                total_bytes: 0,
                clock: 0,
            }),
        }
    }
    pub fn get(&self, key: &Path) -> Option<Arc<Vec<u8>>> {
        let mut guard = self.inner.lock().unwrap();
        guard.clock += 1;
        let now = guard.clock;
        if let Some((data, stamp)) = guard.entries.get_mut(key) {
            *stamp = now;
            return Some(Arc::clone(data));
        }
        None
    }
    pub fn insert(&self, key: PathBuf, data: Arc<Vec<u8>>) {
        let size = data.len();
        if size == 0 || size > self.max_bytes / 4 {
            return;
        }
        let mut guard = self.inner.lock().unwrap();
        guard.clock += 1;
        let now = guard.clock;
        if let Some((prev, _)) = guard.entries.insert(key, (data, now)) {
            guard.total_bytes = guard.total_bytes.saturating_sub(prev.len());
        }
        guard.total_bytes += size;
        if guard.total_bytes > self.max_bytes {
            let target = self.max_bytes * 7 / 8;
            let mut victims: Vec<(u64, PathBuf, usize)> = guard
                .entries
                .iter()
                .map(|(k, (v, ts))| (*ts, k.clone(), v.len()))
                .collect();
            victims.sort_unstable_by_key(|(ts, _, _)| *ts);
            for (_, k, len) in victims {
                if guard.total_bytes <= target {
                    break;
                }
                if guard.entries.remove(&k).is_some() {
                    guard.total_bytes = guard.total_bytes.saturating_sub(len);
                }
            }
        }
    }
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.inner.lock().unwrap().entries.len()
    }
    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.inner.lock().unwrap().total_bytes
    }
}

pub type InflightSlot = Arc<(Mutex<Option<Result<Arc<Vec<u8>>, String>>>, Condvar)>;

#[derive(Default, Serialize)]
pub struct Progress {
    pub busy: bool,
    pub label: String,
    pub done: usize,
    pub total: usize,
    pub error: String,
}
pub struct Catalog {
    pub home: PathBuf,
    pub progress: Mutex<Progress>,
    pub revision: AtomicU64,
    pub import: Mutex<Option<crate::transfer::Batch>>,
    pub editor: Mutex<Option<Arc<crate::edits::Session>>>,
    pub editor_seq: AtomicU64,
    pub io: Mutex<()>,
    pub last_view: Mutex<Instant>,
    pub preview_cache: PreviewCache,
    pub inflight: Mutex<HashMap<PathBuf, InflightSlot>>,
    // Imported LUTs by SHA-256, so repeated renders never read SQLite.
    pub lut_cache: Mutex<HashMap<String, Arc<crate::grading::CubeLut>>>,
    pool: Arc<Mutex<Vec<Connection>>>,
    library_gen: AtomicU64,
    library_cache: Mutex<Option<(u64, u64, Arc<Vec<u8>>)>>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Source {
    pub id: i64,
    pub path: PathBuf,
    pub serial: u32,
    pub dest: bool,
}
#[derive(Clone, Debug)]
pub struct Item {
    pub id: i64,
    pub path: PathBuf,
    pub source: Source,
    pub stamp: i64,
    pub size: u64,
    pub orient: u32,
    pub edit: Option<String>,
    pub status: String,
}
pub fn supported(p: &Path) -> bool {
    media::kind(p).is_some()
}
pub fn regular(md: &fs::Metadata) -> bool {
    crate::platform::is_regular_entry(md)
}
#[inline]
fn ignored_dir(name: &std::ffi::OsStr) -> bool {
    let Some(s) = name.to_str() else {
        return false;
    };
    s.starts_with('.')
        || s.eq_ignore_ascii_case("$recycle.bin")
        || s.eq_ignore_ascii_case("system volume information")
        || s.eq_ignore_ascii_case("cache")
        || s.eq_ignore_ascii_case("adjustments")
        || s.eq_ignore_ascii_case("captureonecache")
        || s.eq_ignore_ascii_case("thumbnails")
}
#[inline]
fn lower_path(s: &str) -> String {
    if s.is_ascii() {
        s.to_ascii_lowercase()
    } else {
        s.to_lowercase()
    }
}
pub fn walk(
    root: &Path,
    raw: bool,
    files: &mut Vec<(PathBuf, fs::Metadata)>,
    errors: &mut Vec<String>,
) {
    let rd = match fs::read_dir(root) {
        Ok(v) => v,
        Err(e) => {
            errors.push(format!("{}  {e}", root.display()));
            return;
        }
    };
    for entry in rd {
        let e = match entry {
            Ok(e) => e,
            Err(e) => {
                errors.push(e.to_string());
                continue;
            }
        };
        let p = e.path();
        let Ok(md) = e.metadata() else {
            errors.push(format!("Cannot read {}", p.display()));
            continue;
        };
        if !regular(&md) {
            continue;
        }
        if md.is_dir() {
            if ignored_dir(&e.file_name()) {
                continue;
            }
            walk(&p, raw, files, errors);
        } else if md.is_file() && (supported(&p) || raw && media::raw(&p)) {
            files.push((p, md));
        }
    }
}
pub fn source_row(row: &rusqlite::Row) -> rusqlite::Result<Source> {
    Ok(Source {
        id: row.get(0)?,
        path: PathBuf::from(row.get::<_, String>(1)?),
        serial: row.get(2)?,
        dest: row.get(3)?,
    })
}
impl Source {
    pub fn writable(&self) -> bool {
        !self
            .path
            .to_string_lossy()
            .to_lowercase()
            .contains("captureone")
    }
    pub fn online(&self) -> bool {
        media::serial(&self.path).ok() == Some(self.serial)
    }
    pub fn check(&self) -> Result<()> {
        ensure!(
            self.online(),
            "Drive offline or different volume at {}",
            self.path.display()
        );
        ensure!(
            self.path.is_dir() && regular(&fs::symlink_metadata(&self.path)?),
            "Source folder unavailable: {}",
            self.path.display()
        );
        Ok(())
    }
}
impl Item {
    pub fn state_with_online(&self, online: bool) -> &'static str {
        if !online {
            return "offline";
        }
        match fs::metadata(&self.path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => "missing",
            Ok(md) if md.is_file() && md.len() != 0 => {
                if md.len() != self.size || media::stamp(&md) != self.stamp {
                    "changed"
                } else if self.status == "unreadable" || fs::File::open(&self.path).is_err() {
                    "unreadable"
                } else {
                    ""
                }
            }
            _ => "unreadable",
        }
    }
    pub fn state(&self) -> &'static str {
        self.state_with_online(self.source.online())
    }
    pub fn verify(&self) -> Result<()> {
        let state = self.state();
        ensure!(state.is_empty(), "{} ({state})", self.path.display());
        Ok(())
    }
    pub fn cache(&self, cat: &Catalog, width: u32) -> PathBuf {
        let path = self.original_cache(cat, width);
        match &self.edit {
            Some(recipe) => path.with_extension(format!("edit1-{}.jpg", crate::edits::tag(recipe))),
            None => path,
        }
    }
    pub fn original_cache(&self, cat: &Catalog, width: u32) -> PathBuf {
        cat.home.join("Previews").join(format!(
            "{}-{}-{}-{}-{}.jpg",
            self.source.serial, self.id, self.stamp, self.size, width
        ))
    }
}

#[derive(Serialize)]
struct RootDto<'a> {
    id: i64,
    path: &'a Path,
    online: bool,
    dest: bool,
}
#[derive(Serialize)]
struct AlbumDto {
    id: i64,
    name: String,
    year: Option<i32>,
    cursor: Option<i64>,
    ids: Vec<i64>,
}
#[derive(Serialize)]
struct ItemRowDto(
    i64,
    String,
    bool,
    String,
    u32,
    u32,
    u32,
    bool,
    i64,
    String,
    i64,
    Option<f64>,
    Option<f64>,
);
#[derive(Serialize)]
struct LibraryDto<'a> {
    items: Vec<ItemRowDto>,
    edits: Value,
    albums: Vec<AlbumDto>,
    roots: Vec<RootDto<'a>>,
    settings: HashMap<String, String>,
    home: &'a Path,
    #[serde(rename = "systemTheme")]
    system_theme: Option<crate::platform::SystemTheme>,
}

impl Catalog {
    pub fn open(home: PathBuf, defaults: bool) -> Result<Shared> {
        fs::create_dir_all(home.join("Previews"))?;
        let s = Arc::new(Self {
            home,
            progress: Default::default(),
            revision: AtomicU64::new(1),
            import: Mutex::new(None),
            editor: Mutex::new(None),
            editor_seq: AtomicU64::new(0),
            io: Mutex::new(()),
            last_view: Mutex::new(Instant::now()),
            preview_cache: PreviewCache::new(64 * 1024 * 1024),
            inflight: Mutex::new(HashMap::new()),
            lut_cache: Mutex::new(HashMap::new()),
            pool: Arc::new(Mutex::new(Vec::with_capacity(8))),
            library_gen: AtomicU64::new(1),
            library_cache: Mutex::new(None),
        });
        let db = s.db()?;
        db.execute_batch("PRAGMA journal_mode=WAL;
   CREATE TABLE IF NOT EXISTS roots(id INTEGER PRIMARY KEY,path TEXT NOT NULL UNIQUE COLLATE NOCASE,serial INTEGER NOT NULL,dest INTEGER NOT NULL DEFAULT 0);
   CREATE TABLE IF NOT EXISTS media(id INTEGER PRIMARY KEY,path TEXT NOT NULL UNIQUE COLLATE NOCASE,root INTEGER REFERENCES roots(id),
     bytes INTEGER,stamp INTEGER,kind INTEGER,date TEXT,estimated INTEGER,w INTEGER,h INTEGER,orientation INTEGER,seconds INTEGER,lat REAL,lon REAL,
     status TEXT NOT NULL DEFAULT '',favorite INTEGER NOT NULL DEFAULT 0,custom TEXT,sha TEXT);
   CREATE INDEX IF NOT EXISTS by_size ON media(bytes);
   CREATE INDEX IF NOT EXISTS by_root ON media(root);
   CREATE INDEX IF NOT EXISTS by_date ON media(coalesce(custom,date) DESC,id DESC);
   CREATE TABLE IF NOT EXISTS albums(id INTEGER PRIMARY KEY,name TEXT NOT NULL UNIQUE COLLATE NOCASE, year INTEGER, cursor INTEGER);
   CREATE TABLE IF NOT EXISTS membership(album INTEGER REFERENCES albums(id) ON DELETE CASCADE,media INTEGER REFERENCES media(id), PRIMARY KEY(album,media));
   CREATE TABLE IF NOT EXISTS settings(name TEXT PRIMARY KEY,val TEXT NOT NULL);
   CREATE TABLE IF NOT EXISTS edits(media INTEGER PRIMARY KEY REFERENCES media(id) ON DELETE CASCADE,stamp INTEGER NOT NULL,bytes INTEGER NOT NULL,recipe TEXT NOT NULL);
   CREATE TABLE IF NOT EXISTS presets(id INTEGER PRIMARY KEY,name TEXT NOT NULL UNIQUE COLLATE NOCASE,category TEXT NOT NULL DEFAULT 'custom',recipe TEXT NOT NULL,created TEXT DEFAULT CURRENT_TIMESTAMP);
   CREATE TABLE IF NOT EXISTS lut_blobs(sha TEXT PRIMARY KEY,size INTEGER NOT NULL,data BLOB NOT NULL);
   CREATE TABLE IF NOT EXISTS imports(id INTEGER PRIMARY KEY,media INTEGER REFERENCES media(id),src TEXT,verified TEXT DEFAULT CURRENT_TIMESTAMP);
   CREATE TABLE IF NOT EXISTS stack_features(media INTEGER PRIMARY KEY REFERENCES media(id) ON DELETE CASCADE,stamp INTEGER NOT NULL,bytes INTEGER NOT NULL,version INTEGER NOT NULL,rgb BLOB NOT NULL);")?;
        if defaults {
            for &(path, dest) in crate::platform::default_sources() {
                let exists: bool = db
                    .prepare_cached("SELECT EXISTS(SELECT 1 FROM roots WHERE path=?)")?
                    .query_row([path], |r| r.get(0))?;
                if !exists && Path::new(path).is_dir() {
                    s.add_source(Path::new(path), dest)?;
                }
            }
        }
        drop(db);
        Ok(s)
    }
    pub fn db(&self) -> Result<DbConn> {
        if let Some(conn) = self.pool.lock().unwrap().pop() {
            return Ok(DbConn {
                conn: Some(conn),
                pool: Arc::clone(&self.pool),
            });
        }
        let db = Connection::open(self.home.join("Library.sqlite"))?;
        db.busy_timeout(Duration::from_secs(10))?;
        db.execute_batch(
            "PRAGMA foreign_keys=ON;PRAGMA synchronous=NORMAL;PRAGMA temp_store=MEMORY;PRAGMA cache_size=-32000;PRAGMA mmap_size=268435456;",
        )?;
        Ok(DbConn {
            conn: Some(db),
            pool: Arc::clone(&self.pool),
        })
    }
    pub fn invalidate_library(&self) {
        self.library_gen.fetch_add(1, Ordering::Relaxed);
    }
    pub fn add_source(&self, p: &Path, dest: bool) -> Result<()> {
        let db = self.db()?;
        ensure!(
            p.is_dir() && p.parent().is_some() && regular(&fs::symlink_metadata(p)?),
            "Choose a local photo folder."
        );
        let sn = media::serial(p)?;
        db.execute("INSERT OR IGNORE INTO roots(path,serial,dest) VALUES(?1,?2,?3 AND NOT EXISTS(SELECT 1 FROM roots WHERE dest))",params![p.to_string_lossy(),sn,dest&&!p.to_string_lossy().to_lowercase().contains("captureone")])?;
        self.invalidate_library();
        Ok(())
    }
    pub fn sources_with(db: &Connection) -> Result<Vec<Source>> {
        let mut stmt = db.prepare_cached("SELECT id,path,serial,dest FROM roots ORDER BY id DESC")?;
        let rows = stmt
            .query_map([], source_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }
    pub fn sources(&self) -> Result<Vec<Source>> {
        let db = self.db()?;
        Self::sources_with(&db)
    }
    pub fn item(db: &impl ConnRef, id: i64) -> Result<Item> {
        let mut stmt = db.as_conn().prepare_cached(
            "SELECT r.id,r.path,r.serial,r.dest,m.path,m.bytes,m.stamp,m.orientation,m.status,e.recipe
             FROM media m JOIN roots r ON m.root=r.id LEFT JOIN edits e
             ON e.media=m.id AND m.stamp=e.stamp AND m.bytes=e.bytes WHERE m.id=?",
        )?;
        stmt.query_row([id], |r| {
            Ok(Item {
                id,
                source: source_row(r)?,
                path: PathBuf::from(r.get::<_, String>(4)?),
                size: r.get::<_, i64>(5)? as u64,
                stamp: r.get(6)?,
                orient: r.get(7)?,
                status: r.get(8)?,
                edit: r.get(9)?,
            })
        })
        .context("Unknown photo")
    }
    pub fn refresh(&self) {
        self.invalidate_library();
        self.revision.fetch_add(1, Ordering::Relaxed);
    }
    pub fn run(
        self: &Shared,
        label: &str,
        job: impl FnOnce(&Shared) -> Result<String> + Send + 'static,
    ) -> Result<()> {
        let mut state = self.progress.lock().unwrap();
        ensure!(!state.busy, "Please wait for {} to finish.", state.label);
        *state = Progress {
            busy: true,
            label: label.into(),
            ..Default::default()
        };
        drop(state);
        let cat = self.clone();
        let label = label.to_owned();
        std::thread::spawn(move || {
            media::com_init();
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&cat)))
                .unwrap_or_else(|_| {
                    Err(anyhow::anyhow!(
                        "The operation stopped unexpectedly. Review the files and retry."
                    ))
                });
            let mut s = cat.progress.lock().unwrap();
            s.busy = false;
            match result {
                Ok(label) => s.label = label,
                Err(e) => {
                    s.label.clear();
                    s.error = format!("{e:#}")
                }
            }
            if label == "Copying and verifying" {
                cat.refresh();
            }
        });
        Ok(())
    }
    pub fn update(&self, done: usize, total: usize) {
        let mut s = self.progress.lock().unwrap();
        s.done = done;
        s.total = total;
    }
    pub fn scan(&self) -> Result<String> {
        let mut db = self.db()?;
        let mut errors = vec![];
        let mut count = 0;
        let mut total = 0;
        let mut jobs = vec![];
        let mut changed = false;
        let sources = Self::sources_with(&db)?;
        for s in sources {
            if !s.online() {
                changed |= db.execute(
                    "UPDATE media SET status='offline' WHERE root=? AND status!='offline'",
                    [s.id],
                )? > 0;
                continue;
            }
            if let Err(e) = s.check() {
                db.execute("UPDATE media SET status='checking' WHERE root=?", [s.id])?;
                errors.push(e.to_string());
                changed = true;
                continue;
            }
            let mut files = vec![];
            let mut local = vec![];
            walk(&s.path, false, &mut files, &mut local);
            let mut stamped: Vec<(PathBuf, fs::Metadata, i64)> = files
                .into_iter()
                .map(|(p, md)| {
                    let st = media::stamp(&md);
                    (p, md, st)
                })
                .collect();
            stamped.sort_unstable_by_key(|(_, _, st)| std::cmp::Reverse(*st));
            total += stamped.len();
            jobs.push((s, stamped, local));
        }
        self.update(0, total);
        let mut next = 250;
        for (s, files, local) in jobs {
            let mut known = HashMap::with_capacity(files.len() + 64);
            {
                let mut stmt = db.prepare_cached(
                    "SELECT path,id,stamp,bytes,status FROM media WHERE root=?",
                )?;
                let mut rows = stmt.query([s.id])?;
                while let Some(r) = rows.next()? {
                    let path_ref = r.get_ref(0)?.as_str()?;
                    known.insert(
                        lower_path(path_ref),
                        (
                            r.get::<_, i64>(1)?,
                            r.get::<_, i64>(2)?,
                            r.get::<_, i64>(3)? as u64,
                            r.get::<_, String>(4)?,
                        ),
                    );
                }
            }
            for chunk in files.chunks(128) {
                let mut writes = vec![];
                let mut restored = vec![];
                for (p, md, file_stamp) in chunk {
                    count += 1;
                    let key = lower_path(&p.to_string_lossy());
                    if let Some((id, stamp, size, state)) = known.remove(&key)
                        && *file_stamp == stamp
                        && md.len() == size
                    {
                        if !state.is_empty() && state != "unreadable" {
                            restored.push(id)
                        }
                        continue;
                    }
                    let info = media::info(p, md);
                    writes.push((p, md, info))
                }
                if !writes.is_empty() || !restored.is_empty() {
                    let tx = db.transaction()?;
                    {
                        let mut restore_stmt =
                            tx.prepare_cached("UPDATE media SET status='' WHERE id=?")?;
                        for id in restored {
                            restore_stmt.execute([id])?;
                        }
                    }
                    for (p, md, m) in writes {
                        save(&tx, &s, p, md, &m, None)?;
                    }
                    tx.commit()?;
                    changed = true;
                    if count >= next {
                        self.refresh();
                        next = count + 3500;
                    }
                }
                self.update(count, total);
            }
            if !known.is_empty() {
                let tx = db.transaction()?;
                let online = s.online();
                {
                    let mut st_stmt =
                        tx.prepare_cached("UPDATE media SET status=? WHERE id=?")?;
                    for (_, (id, _, _, old)) in known {
                        let state = if !online {
                            "offline"
                        } else if local.is_empty() {
                            "missing"
                        } else {
                            "checking"
                        };
                        if state != old {
                            changed = true;
                            st_stmt.execute(params![state, id])?;
                        }
                    }
                }
                tx.commit()?;
            }
            errors.extend(local);
        }
        if changed {
            self.refresh();
        }
        if !errors.is_empty() {
            bail!(
                "{} locations could not be checked. {}",
                errors.len(),
                errors[0]
            );
        }
        Ok(format!("Checked {count} files"))
    }
    fn load_memberships(db: &Connection) -> Result<HashMap<i64, Vec<i64>>> {
        let mut by_album: HashMap<i64, Vec<i64>> = HashMap::new();
        let mut stmt =
            db.prepare_cached("SELECT album, media FROM membership ORDER BY album, rowid")?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            by_album.entry(r.get(0)?).or_default().push(r.get(1)?);
        }
        Ok(by_album)
    }
    pub fn library(&self) -> Result<Value> {
        let db = self.db()?;
        let sources = Self::sources_with(&db)?;
        let mut roots = Vec::with_capacity(sources.len());
        let mut offline = Vec::new();
        for s in sources {
            let online = s.online();
            if !online {
                offline.push(s.id)
            }
            roots.push(json!({"id":s.id,"path":s.path,"online":online,"dest":s.dest}));
        }
        let approx: usize = db
            .prepare_cached("SELECT count(*) FROM media")?
            .query_row([], |r| r.get::<_, i64>(0))
            .unwrap_or(0) as usize;
        let mut items = Vec::with_capacity(approx);
        {
            let mut stmt = db.prepare_cached("SELECT id,path,kind,coalesce(custom,date),w,h,seconds,favorite,root,status,stamp,lat,lon FROM media ORDER BY coalesce(custom,date) DESC,id DESC")?;
            let mut rows = stmt.query([])?;
            let has_offline = !offline.is_empty();
            while let Some(r) = rows.next()? {
                let root = r.get::<_, i64>(8)?;
                let path_str = r.get_ref(1)?.as_str()?;
                let name = path_str.rsplit(['\\', '/']).next().unwrap_or_default();
                let status_str = if has_offline && offline.contains(&root) {
                    "offline"
                } else {
                    r.get_ref(9)?.as_str()?
                };
                let date_str = r.get_ref(3)?.as_str()?;
                let lat = r
                    .get::<_, Option<f64>>(11)?
                    .and_then(Number::from_f64)
                    .map_or(Value::Null, Value::Number);
                let lon = r
                    .get::<_, Option<f64>>(12)?
                    .and_then(Number::from_f64)
                    .map_or(Value::Null, Value::Number);
                items.push(Value::Array(vec![
                    Value::Number(Number::from(r.get::<_, i64>(0)?)),
                    Value::String(name.to_owned()),
                    Value::Bool(r.get::<_, bool>(2)?),
                    Value::String(date_str.to_owned()),
                    Value::Number(Number::from(r.get::<_, u32>(4)?)),
                    Value::Number(Number::from(r.get::<_, u32>(5)?)),
                    Value::Number(Number::from(r.get::<_, u32>(6)?)),
                    Value::Bool(r.get::<_, bool>(7)?),
                    Value::Number(Number::from(root)),
                    Value::String(status_str.to_owned()),
                    Value::Number(Number::from(r.get::<_, i64>(10)?)),
                    lat,
                    lon,
                ]));
            }
        }
        let mut memberships = Self::load_memberships(&db)?;
        let albums = {
            let mut stmt =
                db.prepare_cached("SELECT id,name,year,cursor FROM albums ORDER BY id DESC")?;
            stmt.query_map([], |r| {
                let id = r.get::<_, i64>(0)?;
                let ids = memberships.remove(&id).unwrap_or_default();
                Ok(json!({"id":id,"name":r.get::<_,String>(1)?,"year":r.get::<_,Option<i32>>(2)?,"cursor":r.get::<_,Option<i64>>(3)?,"ids":ids}))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
        };
        let settings = {
            let mut stmt = db.prepare_cached("SELECT name,val FROM settings")?;
            stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
                .collect::<rusqlite::Result<HashMap<_, _>>>()?
        };
        Ok(
            json!({"items":items,"edits":crate::edits::library(&db)?,"albums":albums,"roots":roots,"settings":settings,"home":self.home,"systemTheme":crate::platform::system_theme()}),
        )
    }
    /// Fast direct-serialized JSON payload for `/api {"action":"library"}`, bypassing
    /// the 26k+ `serde_json::Value` DOM allocation and caching by `(library_gen, online_mask)`.
    pub fn library_json(&self) -> Result<Arc<Vec<u8>>> {
        let db = self.db()?;
        let sources = Self::sources_with(&db)?;
        let mut online_flags = Vec::with_capacity(sources.len());
        let mut online_mask = 0u64;
        let mut offline = Vec::new();
        for (idx, s) in sources.iter().enumerate() {
            let online = s.online();
            online_flags.push(online);
            if online && idx < 64 {
                online_mask |= 1u64 << idx;
            } else if !online {
                offline.push(s.id);
            }
        }
        let generation = self.library_gen.load(Ordering::Relaxed);
        if let Some((cached_gen, cached_mask, bytes)) = self.library_cache.lock().unwrap().as_ref()
            && *cached_gen == generation
            && *cached_mask == online_mask
        {
            return Ok(Arc::clone(bytes));
        }

        let approx: usize = db
            .prepare_cached("SELECT count(*) FROM media")?
            .query_row([], |r| r.get::<_, i64>(0))
            .unwrap_or(0) as usize;
        let mut items = Vec::with_capacity(approx);
        {
            let mut stmt = db.prepare_cached("SELECT id,path,kind,coalesce(custom,date),w,h,seconds,favorite,root,status,stamp,lat,lon FROM media ORDER BY coalesce(custom,date) DESC,id DESC")?;
            let mut rows = stmt.query([])?;
            let has_offline = !offline.is_empty();
            while let Some(r) = rows.next()? {
                let root = r.get::<_, i64>(8)?;
                let path_str = r.get_ref(1)?.as_str()?;
                let name = path_str
                    .rsplit(['\\', '/'])
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                let status = if has_offline && offline.contains(&root) {
                    "offline".to_owned()
                } else {
                    r.get_ref(9)?.as_str()?.to_owned()
                };
                items.push(ItemRowDto(
                    r.get(0)?,
                    name,
                    r.get(2)?,
                    r.get_ref(3)?.as_str()?.to_owned(),
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    root,
                    status,
                    r.get(10)?,
                    r.get(11)?,
                    r.get(12)?,
                ));
            }
        }
        let mut memberships = Self::load_memberships(&db)?;
        let albums = {
            let mut stmt =
                db.prepare_cached("SELECT id,name,year,cursor FROM albums ORDER BY id DESC")?;
            stmt.query_map([], |r| {
                let id = r.get::<_, i64>(0)?;
                let ids = memberships.remove(&id).unwrap_or_default();
                Ok(AlbumDto {
                    id,
                    name: r.get(1)?,
                    year: r.get(2)?,
                    cursor: r.get(3)?,
                    ids,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
        };
        let settings = {
            let mut stmt = db.prepare_cached("SELECT name,val FROM settings")?;
            stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
                .collect::<rusqlite::Result<HashMap<_, _>>>()?
        };
        let roots: Vec<RootDto<'_>> = sources
            .iter()
            .zip(online_flags)
            .map(|(s, online)| RootDto {
                id: s.id,
                path: &s.path,
                online,
                dest: s.dest,
            })
            .collect();
        let dto = LibraryDto {
            items,
            edits: crate::edits::library(&db)?,
            albums,
            roots,
            settings,
            home: &self.home,
            system_theme: crate::platform::system_theme(),
        };
        let mut buf = Vec::with_capacity(approx.saturating_mul(96).max(4096));
        serde_json::to_writer(&mut buf, &dto)?;
        let bytes = Arc::new(buf);
        if self.library_gen.load(Ordering::Relaxed) == generation {
            *self.library_cache.lock().unwrap() =
                Some((generation, online_mask, Arc::clone(&bytes)));
        }
        Ok(bytes)
    }
    /// Runs concurrently while WebView2 initializes so the initial library payload
    /// and first viewport's cached thumbnails are already hot in RAM.
    pub fn prewarm_startup(&self) {
        let _ = self.library_json();
        let Ok(db) = self.db() else { return };
        let ids: Vec<i64> = db
            .prepare_cached(
                "SELECT id FROM media ORDER BY coalesce(custom,date) DESC, id DESC LIMIT 32",
            )
            .and_then(|mut s| {
                s.query_map([], |r| r.get::<_, i64>(0))?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .unwrap_or_default();
        let mut paths = Vec::with_capacity(ids.len());
        for id in ids {
            if let Ok(item) = Self::item(&db, id) {
                paths.push(item.cache(self, 520));
            }
        }
        drop(db);
        for cache in paths {
            if let Ok(bytes) = fs::read(&cache) {
                self.preview_cache.insert(cache, Arc::new(bytes));
            }
        }
    }
    pub fn snapshot(&self) -> Result<PathBuf> {
        let folder = self.home.join("Snapshots");
        fs::create_dir_all(&folder)?;
        let dest = folder.join(format!(
            "Library-{}.sqlite",
            chrono::Local::now().format("%Y-%m-%d_%H-%M-%S-%3f")
        ));
        self.db()?.backup("main", &dest, Some(|_| {}))?;
        Ok(dest)
    }
    pub fn prune(&self) -> u64 {
        let mut entries = vec![];
        let mut total = 0;
        if let Ok(list) = fs::read_dir(self.home.join("Previews")) {
            for e in list.flatten() {
                let name = e.file_name();
                let is_jpg = name
                    .to_str()
                    .is_some_and(|s| s.len() > 4 && s[s.len() - 4..].eq_ignore_ascii_case(".jpg"));
                if is_jpg
                    && let Ok(md) = e.metadata()
                {
                    entries.push((
                        md.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                        md.len(),
                        e.path(),
                    ));
                    total += md.len();
                }
            }
        }
        entries.sort_unstable();
        for (_, size, p) in entries {
            if total < 6_000_000_000 {
                break;
            }
            if fs::remove_file(p).is_ok() {
                total -= size
            }
        }
        total
    }
}
pub fn save(
    db: &Connection,
    root: &Source,
    path: &Path,
    md: &fs::Metadata,
    m: &Info,
    sha: Option<&str>,
) -> Result<i64> {
    let mut st=db.prepare_cached("INSERT INTO media(path,root,bytes,stamp,kind,date,estimated,w,h,orientation,seconds,lat,lon,status,sha)
 VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(path) DO UPDATE SET bytes=excluded.bytes,stamp=excluded.stamp,date=excluded.date,
 estimated=excluded.estimated,w=excluded.w,h=excluded.h,orientation=excluded.orientation,seconds=excluded.seconds,lat=excluded.lat,lon=excluded.lon,
 status=excluded.status,sha=excluded.sha RETURNING id")?;
    let status = if md.len() == 0 { "unreadable" } else { "" };
    Ok(st.query_row(
        params![
            path.to_string_lossy(),
            root.id,
            md.len() as i64,
            media::stamp(md),
            media::kind(path),
            m.date,
            m.estimated,
            m.w,
            m.h,
            m.orient,
            m.duration,
            m.lat,
            m.lon,
            status,
            sha
        ],
        |r| r.get(0),
    )?)
}
