use crate::{
    catalog::{Catalog, InflightSlot, Shared},
    edits, media, transfer,
};
use anyhow::{Context, Result, bail, ensure};
use rusqlite::params;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};
use wry::{
    RequestAsyncResponder,
    http::{Request, Response},
};

fn number(v: &Value) -> Result<i64> {
    v.as_i64().context("Missing item")
}
fn string(v: &Value) -> Result<&str> {
    v.as_str().context("Missing text")
}
fn ids(args: &Value) -> Result<Vec<i64>> {
    Ok(serde_json::from_value(args["ids"].clone())?)
}
// Shell dialogs need an STA. Our long-lived decoding workers are MTA.
fn picker(title: &'static str) -> Result<Option<PathBuf>> {
    std::thread::spawn(move || rfd::FileDialog::new().set_title(title).pick_folder())
        .join()
        .map_err(|_| anyhow::anyhow!("Could not open the folder chooser"))
}
pub fn api(c: &Shared, v: Value) -> Result<Value> {
    let action = string(&v["action"])?;
    let id = || number(&v["id"]);
    match action {
        "progress" => {
            let volumes = c
                .sources()?
                .into_iter()
                .map(|r| r.online())
                .collect::<Vec<_>>();
            let s = c.progress.lock().unwrap();
            return Ok(
                json!({"volumes":volumes,"job":*s,"rev":c.revision.load(Ordering::Relaxed)}),
            );
        }
        "library" => return c.library(),
        "beginEdit" => return edits::begin(c, id()?, number(&v["stamp"])?),
        "saveEdit" => {
            return edits::save(
                c,
                number(&v["token"])? as u64,
                serde_json::from_value(v["edit"].clone())?,
            );
        }
        "endEdit" => edits::end(c, number(&v["token"])? as u64),
        "savePreset" => {
            return Ok(serde_json::to_value(edits::save_preset(
                &*c.db()?,
                string(&v["name"])?,
                serde_json::from_value(v["recipe"].clone())?,
            )?)?);
        }
        "renamePreset" => {
            let name = string(&v["name"])?;
            return Ok(serde_json::to_value(edits::rename_preset(&*c.db()?, id()?, name)?)?);
        }
        "deletePreset" => {
            return Ok(serde_json::to_value(edits::delete_preset(&*c.db()?, id()?)?)?);
        }
        "importLuts" => return edits::import_luts(c),
        "pickSamples" => return edits::pick_samples(c, number(&v["token"])? as u64),
        "addLibrarySample" => {
            return edits::add_library_sample(c, number(&v["token"])? as u64, id()?);
        }
        "removeSample" => {
            return edits::remove_sample(
                c,
                number(&v["token"])? as u64,
                number(&v["key"])? as u64,
            );
        }
        "clearSamples" => edits::clear_samples(c, number(&v["token"])? as u64)?,
        "matchLook" => {
            return edits::match_samples(
                c,
                number(&v["token"])? as u64,
                serde_json::from_value(v["keys"].clone())?,
            );
        }
        "stackPlan" => return Ok(serde_json::to_value(crate::stacks::plan(c)?)?),
        "stackBatch" => {
            let runs: Vec<Vec<i64>> = serde_json::from_value(v["runs"].clone())?;
            // Let the idle thumbnail worker yield the drive to the current scan.
            *c.last_view.lock().unwrap() = std::time::Instant::now();
            return Ok(serde_json::to_value(crate::stacks::analyze(c, &runs)?)?);
        }
        "scan" => c.run("Checking originals", |cat| cat.scan())?,
        "addSource" => {
            let Some(path) = picker("Index a photo folder in place")? else {
                return Ok(Value::Null);
            };
            ensure!(
                !transfer::overlaps(&path, &c.home)?,
                "Choose a folder separate from the catalog"
            );
            for s in c.sources()? {
                ensure!(
                    !transfer::overlaps(&path, &s.path)?,
                    "Choose a separate folder outside the existing sources."
                );
            }
            c.add_source(&path, true)?;
            c.run("Indexing photos", |cat| cat.scan())?;
        }
        "destination" => {
            let db = c.db()?;
            let source = Catalog::sources_with(&db)?
                .into_iter()
                .find(|s| Some(s.id) == v["id"].as_i64())
                .context("Choose a source")?;
            source.check()?;
            ensure!(
                source.writable(),
                "Keep Capture One read-only. Pick a separate source for imports."
            );
            db.execute("UPDATE roots SET dest=(id=?)", [source.id])?;
            c.invalidate_library();
        }
        "snapshot" => return Ok(json!(c.snapshot()?)),
        "details" => {
            let (f, date, estimated, custom) = {
                let db = c.db()?;
                let f = Catalog::item(&db, id()?)?;
                let (date, estimated, custom): (String, bool, Option<String>) = db
                    .prepare_cached("SELECT date,estimated,custom FROM media WHERE id=?")?
                    .query_row([f.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
                (f, date, estimated, custom)
            };
            return Ok(
                json!({"path":f.path,"size":f.size,"state":f.state(),"estimated":estimated,"original":date,"custom":custom}),
            );
        }
        "probe" => {
            let list = ids(&v)?;
            ensure!(list.len() <= 512, "Too many items");
            let items = {
                let db = c.db()?;
                let mut out = Vec::with_capacity(list.len());
                for id in list {
                    out.push(Catalog::item(&db, id)?);
                }
                out
            };
            let mut online_by_root: HashMap<i64, bool> = HashMap::new();
            let mut changes = Vec::with_capacity(items.len());
            for f in items {
                let online = *online_by_root
                    .entry(f.source.id)
                    .or_insert_with(|| f.source.online());
                let status = f.state_with_online(online);
                changes.push(json!([f.id, status]));
            }
            return Ok(json!(changes));
        }
        "setting" => {
            let name = string(&v["name"])?;
            let value = string(&v["value"])?;
            ensure!(
                matches!(
                    name,
                    "theme" | "size" | "sidebar" | "memories" | "auto" | "prepare" | "stacks"
                ),
                "Unknown setting"
            );
            c.db()?
                .execute("INSERT OR REPLACE INTO settings VALUES(?,?)", [name, value])?;
            c.invalidate_library();
        }
        "date" => {
            let date = string(&v["value"])?;
            if !date.is_empty() {
                chrono::NaiveDateTime::parse_from_str(date, "%Y-%m-%dT%H:%M:%S")?;
            }
            c.db()?.execute(
                "UPDATE media SET custom=NULLIF(?,'') WHERE id=?",
                params![date, id()?],
            )?;
            c.invalidate_library();
        }
        "favorite" => {
            c.db()?.execute(
                "UPDATE media SET favorite=? WHERE id=?",
                params![v["on"] == true, id()?],
            )?;
            c.invalidate_library();
        }
        "album" => {
            let db = c.db()?;
            let name = string(&v["name"])?.trim();
            ensure!(
                !name.is_empty() && name.chars().count() <= 80,
                "Choose an album name (1–80 characters)."
            );
            if let Some(id) = v["id"].as_i64() {
                db.execute("UPDATE albums SET name=? WHERE id=?", params![name, id])?;
                c.invalidate_library();
            } else {
                db.execute("INSERT INTO albums(name) VALUES(?)", [name])
                    .context("Please choose a different album name")?;
                let rowid = db.last_insert_rowid();
                c.invalidate_library();
                return Ok(json!(rowid));
            }
        }
        "removeAlbum" => {
            c.db()?.execute("DELETE FROM albums WHERE id=?", [id()?])?;
            c.invalidate_library();
        }
        "cursor" => {
            c.db()?.execute(
                "UPDATE albums SET cursor=?,year=? WHERE id=?",
                params![v["cursor"].as_i64(), v["year"].as_i64(), id()?],
            )?;
            c.invalidate_library();
        }
        "membership" => {
            let mut db = c.db()?;
            let tx = db.transaction()?;
            {
                let mut stmt = tx.prepare_cached(if v["on"] == true {
                    "INSERT OR IGNORE INTO membership(album,media) VALUES(?,?)"
                } else {
                    "DELETE FROM membership WHERE album=? AND media=?"
                })?;
                let album = id()?;
                for item in ids(&v)? {
                    stmt.execute([album, item])?;
                }
            }
            tx.commit()?;
            c.invalidate_library();
        }
        "cards" => return Ok(json!(media::cards())),
        "inspect" => {
            let folder = if let Some(d) = v["drive"].as_str() {
                ensure!(media::cards().iter().any(|s| s == d), "Card unavailable");
                Path::new(d).join("DCIM")
            } else {
                let Some(dir) = picker("Select a card or folder to import")? else {
                    return Ok(Value::Null);
                };
                dir
            };
            c.run("Checking for new photos", move |cat| {
                *cat.import.lock().unwrap() = None;
                let batch = transfer::inspect(cat, folder)?;
                *cat.import.lock().unwrap() = Some(batch);
                Ok("Import ready".into())
            })?;
        }
        "batch" => return Ok(serde_json::to_value(&*c.import.lock().unwrap())?),
        "copy" => {
            let indexes: Vec<usize> = serde_json::from_value(v["indexes"].clone())?;
            let batch = c
                .import
                .lock()
                .unwrap()
                .clone()
                .context("Select a source first")?;
            ensure!(
                batch.token == v["token"],
                "Review the new import list before copying"
            );
            c.run("Copying and verifying", move |cat| {
                transfer::import(cat, batch, &indexes)
            })?;
        }
        "export" => {
            let items = ids(&v)?;
            let mode = match v["mode"].as_str() {
                Some("original") => transfer::Export::Original,
                Some("edited") => transfer::Export::Edited,
                Some("book") => transfer::Export::Book,
                _ => bail!("Choose an export format"),
            };
            let Some(path) = picker("Choose a parent folder for the exported copies")? else {
                return Ok(Value::Null);
            };
            c.run("Exporting copies", move |cat| {
                transfer::export(cat, path, &items, mode)
            })?;
        }
        "reveal" => {
            let db = c.db()?;
            let f = Catalog::item(&db, id()?)?;
            f.source.check()?;
            ensure!(f.path.exists(), "File missing");
            std::process::Command::new("explorer.exe")
                .arg("/select,")
                .arg(f.path)
                .spawn()?;
        }
        _ => bail!("Unknown command"),
    }
    Ok(json!(true))
}

const CSP: &str = "default-src 'none'; style-src 'self' 'unsafe-inline'; script-src 'self'; img-src 'self' data:; media-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'";

fn response_with_cache(
    status: u16,
    mime: &str,
    cache_control: &str,
    body: Vec<u8>,
) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("Cache-Control", cache_control)
        .header("Content-Security-Policy", CSP)
        .header("X-Content-Type-Options", "nosniff")
        .body(body)
        .unwrap()
}
fn response(status: u16, mime: &str, body: Vec<u8>) -> Response<Vec<u8>> {
    response_with_cache(status, mime, "no-store", body)
}
fn static_asset(path: &str) -> Option<Response<Vec<u8>>> {
    match path {
        "/" | "/second" => Some(response(
            200,
            "text/html; charset=utf-8",
            include_bytes!("../ui/index.html").to_vec(),
        )),
        "/icon" => Some(response_with_cache(
            200,
            "image/png",
            "private, max-age=3600",
            include_bytes!("../ui/icon.png").to_vec(),
        )),
        "/app.css" => Some(response(
            200,
            "text/css",
            include_bytes!("../ui/app.css").to_vec(),
        )),
        "/app.js" => Some(response(
            200,
            "text/javascript",
            include_bytes!("../ui/app.js").to_vec(),
        )),
        "/editor.js" => Some(response(
            200,
            "text/javascript",
            include_bytes!("../ui/editor.js").to_vec(),
        )),
        "/editor.css" => Some(response(
            200,
            "text/css",
            include_bytes!("../ui/editor.css").to_vec(),
        )),
        _ => None,
    }
}
fn stream(path: &Path, range: Option<&str>) -> Result<Response<Vec<u8>>> {
    let mime = match media::ext(path).as_str() {
        "webm" => "video/webm",
        "avi" => "video/x-msvideo",
        _ => "video/mp4",
    };
    let mut f = fs::File::open(path)?;
    let len = f.metadata()?.len();
    let (start, requested) = range
        .and_then(|s| s.strip_prefix("bytes="))
        .and_then(|s| s.split_once('-'))
        .unwrap_or(("0", ""));
    let start = start.parse::<u64>().unwrap_or_default();
    if start >= len {
        return Ok(Response::builder()
            .status(416)
            .header("Content-Range", format!("bytes */{len}"))
            .body(vec![])?);
    }
    let end = requested
        .parse::<u64>()
        .unwrap_or(len - 1)
        .min(len - 1)
        .min(start + 2 * 1024 * 1024 - 1);
    ensure!(end >= start, "Invalid range");
    let mut bytes = vec![0; (end - start + 1) as usize];
    f.seek(SeekFrom::Start(start))?;
    f.read_exact(&mut bytes)?;
    Ok(Response::builder()
        .status(206)
        .header("Content-Type", mime)
        .header("Accept-Ranges", "bytes")
        .header("Content-Length", bytes.len())
        .header("Content-Range", format!("bytes {start}-{end}/{len}"))
        .body(bytes)?)
}

fn preview_cache_control(req: &Request<Vec<u8>>, width: u32) -> &'static str {
    if width < 32000 && req.uri().query().is_some_and(|q| q.starts_with("v=")) {
        "private, max-age=31536000, immutable"
    } else {
        "no-store"
    }
}

struct InflightGuard<'a> {
    cat: &'a Catalog,
    key: PathBuf,
    slot: InflightSlot,
    outcome: Option<Result<Arc<Vec<u8>>, String>>,
}
impl Drop for InflightGuard<'_> {
    fn drop(&mut self) {
        self.cat.inflight.lock().unwrap().remove(&self.key);
        let res = self
            .outcome
            .take()
            .unwrap_or_else(|| Err("Unable to read item".to_owned()));
        let (lock, cv) = &*self.slot;
        *lock.lock().unwrap() = Some(res);
        cv.notify_all();
    }
}

fn try_cached_preview(c: &Shared, req: &Request<Vec<u8>>) -> Option<Response<Vec<u8>>> {
    let path = req.uri().path();
    let (op, arg) = path.trim_start_matches('/').split_once('/')?;
    let width = match op {
        "thumb" => 520,
        "screen" => 2000,
        _ => return None,
    };
    let id = arg.parse::<i64>().ok()?;
    let item = {
        let db = c.db().ok()?;
        Catalog::item(&db, id).ok()?
    };
    let cache = item.cache(c, width);
    let cc = preview_cache_control(req, width);
    if let Some(bytes) = c.preview_cache.get(&cache) {
        return Some(response_with_cache(200, "image/jpeg", cc, (*bytes).clone()));
    }
    if let Ok(bytes) = fs::read(&cache) {
        c.preview_cache.insert(cache, Arc::new(bytes.clone()));
        return Some(response_with_cache(200, "image/jpeg", cc, bytes));
    }
    None
}

static NEXT: AtomicU64 = AtomicU64::new(0);
pub(crate) fn handle(c: &Shared, req: Request<Vec<u8>>) -> Result<Response<Vec<u8>>> {
    let path = req.uri().path();
    if let Some(asset) = static_asset(path) {
        return Ok(asset);
    }
    if path == "/api" {
        ensure!(req.method() == "POST", "Use POST");
        let body: Value = serde_json::from_slice(req.body())?;
        if body["action"].as_str() == Some("library") {
            let json_bytes = c.library_json()?;
            return Ok(response(200, "application/json", (*json_bytes).clone()));
        }
        let result = api(c, body)?;
        return Ok(response(
            200,
            "application/json",
            serde_json::to_vec(&result)?,
        ));
    }
    // Files dropped on the window arrive as raw bytes with a percent-encoded name.
    let filename = req
        .headers()
        .get("X-Filename")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if path == "/lut-upload" {
        ensure!(req.method() == "POST", "Use POST");
        let added = edits::upload_lut(c, filename, req.body())?;
        return Ok(response(
            200,
            "application/json",
            serde_json::to_vec(&added)?,
        ));
    }
    let (op, arg) = path
        .trim_start_matches('/')
        .split_once('/')
        .context("Unknown route")?;
    if op == "sample-upload" {
        ensure!(req.method() == "POST", "Use POST");
        let added = edits::upload_sample(c, arg.parse()?, filename, req.body())?;
        return Ok(response(
            200,
            "application/json",
            serde_json::to_vec(&added)?,
        ));
    }
    if op == "adjust" {
        ensure!(req.method() == "POST", "Use POST");
        if req.uri().query() == Some("raw=1") {
            let (w, h, bytes) =
                edits::preview_raw(c, arg.parse()?, serde_json::from_slice(req.body())?)?;
            return Ok(Response::builder()
                .status(200)
                .header("Content-Type", "application/octet-stream")
                .header("Cache-Control", "no-store")
                .header("Content-Security-Policy", CSP)
                .header("X-Content-Type-Options", "nosniff")
                .header("X-Width", w)
                .header("X-Height", h)
                .body(bytes)
                .unwrap());
        }
        let bytes = edits::preview(c, arg.parse()?, serde_json::from_slice(req.body())?)?;
        return Ok(response(200, "image/jpeg", bytes));
    }
    if op == "look-thumb" || op == "sample-thumb" {
        let (token, key) = arg.split_once('/').context("Unknown route")?;
        let token = token.parse()?;
        let bytes = if op == "look-thumb" {
            edits::look_thumb(c, token, key)?
        } else {
            edits::sample_thumb(c, token, key.parse()?)?
        };
        return Ok(response(200, "image/jpeg", bytes));
    }
    if op == "incoming" {
        let (p, o) = {
            let lock = c.import.lock().unwrap();
            let file = lock
                .as_ref()
                .and_then(|b| b.files.get(arg.parse::<usize>().ok()?))
                .context("Unknown candidate")?;
            (file.path.clone(), file.info.orient)
        };
        return Ok(response(
            200,
            "image/jpeg",
            media::preview_jpeg(&p, o, 360, 82)?,
        ));
    }
    // Fetch item metadata and release the pooled SQLite handle before any I/O or decode.
    let item = {
        let db = c.db()?;
        Catalog::item(&db, arg.parse()?)?
    };
    if op == "frame" {
        ensure!(
            req.method() == "POST" && media::kind(&item.path) == Some(true),
            "Select a video first"
        );
        item.verify()?;
        let when = req
            .uri()
            .query()
            .and_then(|x| x.parse::<u64>().ok())
            .unwrap_or(0);
        let Some(dir) = picker("Choose where to save the video frame")? else {
            return Ok(response(200, "application/json", b"null".to_vec()));
        };
        let path = transfer::save_frame(c, &dir, &item, when, req.body())?;
        return Ok(response(
            200,
            "application/json",
            serde_json::to_vec(&path)?,
        ));
    }
    if op == "video" {
        ensure!(media::kind(&item.path) == Some(true), "Expected a video");
        item.verify()?;
        return stream(
            &item.path,
            req.headers().get("range").and_then(|v| v.to_str().ok()),
        );
    }
    let width = match op {
        "thumb" => 520,
        "screen" => 2000,
        "full" => 32000,
        _ => bail!("Unknown media"),
    };
    let cc = preview_cache_control(&req, width);
    let cache = item.cache(c, width);
    if width == 32000 {
        item.verify()?;
    } else {
        if let Some(bytes) = c.preview_cache.get(&cache) {
            return Ok(response_with_cache(200, "image/jpeg", cc, (*bytes).clone()));
        }
        if let Ok(bytes) = fs::read(&cache) {
            c.preview_cache.insert(cache, Arc::new(bytes.clone()));
            return Ok(response_with_cache(200, "image/jpeg", cc, bytes));
        }
    }
    // Singleflight deduplication for concurrent uncached preview decodes.
    let mut guard = None;
    if width < 32000 {
        let maybe_wait = {
            let mut map = c.inflight.lock().unwrap();
            if let Some(existing) = map.get(&cache) {
                Some(Arc::clone(existing))
            } else {
                let slot: InflightSlot = Arc::new((Mutex::new(None), Condvar::new()));
                map.insert(cache.clone(), Arc::clone(&slot));
                guard = Some(InflightGuard {
                    cat: c,
                    key: cache.clone(),
                    slot,
                    outcome: None,
                });
                None
            }
        };
        if let Some(slot) = maybe_wait {
            let (lock, cv) = &*slot;
            let mut res = lock.lock().unwrap();
            while res.is_none() {
                res = cv.wait(res).unwrap();
            }
            return match res.as_ref().unwrap() {
                Ok(bytes) => Ok(response_with_cache(200, "image/jpeg", cc, (**bytes).clone())),
                Err(msg) => bail!("{msg}"),
            };
        }
    }

    let generated: Result<Response<Vec<u8>>> = (|| {
        ensure!(item.source.online(), "Drive offline");
        let md = fs::metadata(&item.path)?;
        ensure!(
            media::stamp(&md) == item.stamp && md.len() == item.size,
            "File has changed"
        );
        if width == 32000
            && item.edit.is_none()
            && matches!(media::ext(&item.path).as_str(), "jpg" | "jpeg" | "png")
            && item.size < 150_000_000
        {
            let mime = if media::ext(&item.path) == "png" {
                "image/png"
            } else {
                "image/jpeg"
            };
            return Ok(response(200, mime, fs::read(&item.path)?));
        }
        let q = if width == 520 { 85 } else { 93 };
        let bytes = if item.edit.is_none() {
            match media::preview_jpeg(&item.path, item.orient, width, q) {
                Ok(bytes) => bytes,
                Err(e) => {
                    if media::kind(&item.path) == Some(false) && item.state().is_empty() {
                        if let Ok(db) = c.db() {
                            if db
                                .execute(
                                    "UPDATE media SET status='unreadable' WHERE id=?",
                                    [item.id],
                                )
                                .is_ok()
                            {
                                c.invalidate_library();
                            }
                        }
                    }
                    return Err(e);
                }
            }
        } else {
            let edit = edits::Edit::parse(item.edit.as_deref().unwrap())?;
            let limit = edit.decode_limit(width);
            let img = match media::bitmap(&item.path, item.orient, limit) {
                Ok(img) => img,
                Err(e) => {
                    if media::kind(&item.path) == Some(false) && item.state().is_empty() {
                        if let Ok(db) = c.db() {
                            if db
                                .execute(
                                    "UPDATE media SET status='unreadable' WHERE id=?",
                                    [item.id],
                                )
                                .is_ok()
                            {
                                c.invalidate_library();
                            }
                        }
                    }
                    return Err(e);
                }
            };
            let adjusted = edit.render(c, img, false)?;
            let side = adjusted.width().max(adjusted.height());
            let final_img = if side > width {
                let dim = |n: u32| ((n as f64 * width as f64 / side as f64).round() as u32).max(1);
                image::imageops::resize(
                    &adjusted,
                    dim(adjusted.width()),
                    dim(adjusted.height()),
                    image::imageops::FilterType::Triangle,
                )
            } else {
                adjusted
            };
            media::jpeg(&final_img, q)?
        };
        if item.status == "unreadable" {
            if let Ok(db) = c.db() {
                if db
                    .execute("UPDATE media SET status='' WHERE id=?", [item.id])
                    .is_ok()
                {
                    c.invalidate_library();
                }
            }
        }
        if width < 32000 {
            let tmp =
                cache.with_extension(format!("{}.tmp", NEXT.fetch_add(1, Ordering::Relaxed)));
            if fs::write(&tmp, &bytes).is_ok() {
                let _ = fs::rename(tmp, &cache);
            }
            let shared = Arc::new(bytes.clone());
            c.preview_cache.insert(cache.clone(), Arc::clone(&shared));
            if let Some(g) = guard.as_mut() {
                g.outcome = Some(Ok(shared));
            }
        }
        Ok(response_with_cache(200, "image/jpeg", cc, bytes))
    })();

    if let Err(ref e) = generated
        && let Some(g) = guard.as_mut()
    {
        g.outcome = Some(Err(format!("{e:#}")));
    }
    generated
}

// A single idle worker builds recent previews first. Pause for requests in either window.
// Defer cache pruning until after startup so launch disk I/O stays completely uncontended.
pub fn prepare_previews(c: &Shared) -> Result<()> {
    use std::time::Duration;
    std::thread::sleep(Duration::from_secs(10));
    let wait = || -> Result<()> {
        loop {
            let active = c.progress.lock().unwrap().busy
                || c.last_view.lock().unwrap().elapsed() < Duration::from_secs(4);
            if !active {
                let enabled: bool = {
                    let db = c.db()?;
                    db.prepare_cached(
                        "SELECT NOT EXISTS(SELECT 1 FROM settings WHERE name='prepare' AND val='off')",
                    )?
                    .query_row([], |r| r.get(0))?
                };
                if enabled {
                    return Ok(());
                }
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    };
    wait()?;
    let mut used = c.prune();
    wait()?;
    let ids = {
        let db = c.db()?;
        let mut stmt = db.prepare_cached(
            "SELECT id FROM media WHERE kind=0 AND status='' ORDER BY coalesce(custom,date) DESC,id DESC",
        )?;
        stmt.query_map([], |r| r.get::<_, i64>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    for (n, id) in ids.into_iter().enumerate() {
        if n % 32 == 0 && (used >= 5_000_000_000 || media::free(&c.home)? < 2_000_000_000) {
            break;
        }
        let item = {
            let db = c.db()?;
            Catalog::item(&db, id)?
        };
        if item.cache(c, 520).is_file() {
            continue;
        }
        wait()?;
        if !item.source.online() {
            continue;
        }
        let req = Request::builder()
            .uri(format!("/thumb/{id}"))
            .body(vec![])?;
        if let Ok(res) = handle(c, req) {
            used += res.body().len() as u64;
        }
        std::thread::sleep(Duration::from_millis(35));
    }
    Ok(())
}

type Packet = (Request<Vec<u8>>, RequestAsyncResponder);
fn respond_with(c: &Shared, req: Request<Vec<u8>>, r: RequestAsyncResponder) {
    let resp = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handle(c, req)))
        .unwrap_or_else(|_| Err(anyhow::anyhow!("Unable to read item")))
        .unwrap_or_else(|e| response(400, "text/plain", format!("{e:#}").into_bytes()));
    r.respond(resp);
}
fn is_bg_api(body: &[u8]) -> bool {
    let Ok(s) = std::str::from_utf8(body) else {
        return false;
    };
    s.contains("\"probe\"") || s.contains("\"stackBatch\"")
}
#[derive(Clone)]
pub struct Workers {
    cat: Shared,
    main: crossbeam_channel::Sender<Packet>,
    bg_api: crossbeam_channel::Sender<Packet>,
    cache_fast: crossbeam_channel::Sender<Packet>,
    images: crossbeam_channel::Sender<Packet>,
    viewer: crossbeam_channel::Sender<Packet>,
}
impl Workers {
    pub fn new(cat: &Shared) -> Self {
        fn pool(c: &Shared, n: usize) -> crossbeam_channel::Sender<Packet> {
            let (tx, rx) = crossbeam_channel::unbounded::<Packet>();
            for _ in 0..n {
                let c = Arc::clone(c);
                let rx = rx.clone();
                std::thread::spawn(move || {
                    media::com_init();
                    for (req, r) in rx.iter() {
                        respond_with(&c, req, r);
                    }
                });
            }
            tx
        }
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let main = pool(cat, 4);
        let bg_api = pool(cat, 2);
        let images = pool(cat, cores.clamp(3, 6));
        let viewer = pool(cat, cores.clamp(2, 4));

        // Fast cache-hit pool prevents cached thumbnails/previews from queuing behind
        // slow uncached 40 MP original decodes.
        let (cache_tx, cache_rx) = crossbeam_channel::unbounded::<Packet>();
        for _ in 0..2 {
            let c = Arc::clone(cat);
            let rx = cache_rx.clone();
            let images_tx = images.clone();
            let viewer_tx = viewer.clone();
            std::thread::spawn(move || {
                for (req, r) in rx.iter() {
                    if let Some(resp) = try_cached_preview(&c, &req) {
                        r.respond(resp);
                    } else if req.uri().path().starts_with("/thumb/") {
                        let _ = images_tx.send((req, r));
                    } else {
                        let _ = viewer_tx.send((req, r));
                    }
                }
            });
        }
        Self {
            cat: Arc::clone(cat),
            main,
            bg_api,
            cache_fast: cache_tx,
            images,
            viewer,
        }
    }
    pub fn submit(&self, q: Request<Vec<u8>>, r: RequestAsyncResponder) {
        let p = q.uri().path();
        if let Some(asset) = static_asset(p) {
            r.respond(asset);
            return;
        }
        if p != "/api" {
            *self.cat.last_view.lock().unwrap() = std::time::Instant::now();
        }
        let pool = if p == "/api" {
            if is_bg_api(q.body()) {
                &self.bg_api
            } else {
                &self.main
            }
        } else if p.starts_with("/thumb/") || p.starts_with("/screen/") {
            &self.cache_fast
        } else if p.starts_with("/incoming/") {
            &self.images
        } else if p.starts_with("/video/")
            || p.starts_with("/full/")
            || p.starts_with("/adjust/")
            || p.starts_with("/look-thumb/")
            || p.starts_with("/sample-thumb/")
            || p.starts_with("/sample-upload/")
            || p == "/lut-upload"
        {
            &self.viewer
        } else {
            &self.main
        };
        let _ = pool.send((q, r));
    }
}
