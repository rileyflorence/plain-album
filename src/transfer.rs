use crate::{
    catalog::{self, Catalog, Source},
    media,
};
use anyhow::{Context, Result, bail, ensure};
use rusqlite::{Connection, params};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};
use windows::{Win32::Storage::FileSystem::MoveFileW, core::HSTRING};

#[derive(Clone, Serialize)]
pub struct Candidate {
    pub path: PathBuf,
    pub bytes: u64,
    pub date: String,
    pub video: bool,
    #[serde(skip)]
    pub hash: String,
    #[serde(skip)]
    pub info: media::Info,
}
#[derive(Default, Serialize, Clone)]
pub struct Batch {
    pub folder: PathBuf,
    pub files: Vec<Candidate>,
    pub skipped: usize,
    pub warnings: Vec<String>,
    pub serial: u32,
    pub destination: PathBuf,
    pub token: String,
}
fn digest(path: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    let mut f = File::open(path)?;
    io::copy(&mut f, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}
fn duplicate(db: &Connection, bytes: u64, hash: &str) -> Result<bool> {
    let ids = db
        .prepare_cached("SELECT id FROM media WHERE bytes=?")?
        .query_map([bytes as i64], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<i64>>>()?;
    for id in ids {
        let it = Catalog::item(db, id)?;
        if it.verify().is_ok()
            && let Ok(actual) = digest(&it.path)
            && actual == hash
        {
            return Ok(true);
        }
    }
    Ok(false)
}
pub fn destination(c: &Catalog) -> Result<Source> {
    let s = c
        .sources()?
        .into_iter()
        .find(|r| r.dest)
        .context("Select a destination in Settings first.")?;
    s.check()?;
    ensure!(
        s.writable(),
        "Keep Capture One read-only. Select another destination."
    );
    Ok(s)
}
fn canon(p: &Path) -> Result<PathBuf> {
    let path = if p.exists() {
        p.canonicalize()?
    } else {
        p.to_owned()
    };
    Ok(PathBuf::from(path.to_string_lossy().to_lowercase()))
}
pub fn overlaps(a: &Path, b: &Path) -> Result<bool> {
    let (a, b) = (canon(a)?, canon(b)?);
    Ok(a.starts_with(&b) || b.starts_with(&a))
}
pub fn inspect(c: &Catalog, folder: PathBuf) -> Result<Batch> {
    let dest = destination(c)?;
    ensure!(
        !overlaps(&folder, &dest.path)?,
        "The source and import destination cannot contain each other."
    );
    let db = c.db()?;
    let mut batch = Batch {
        serial: media::serial(&folder)?,
        folder,
        destination: dest.path,
        token: unique(),
        ..Default::default()
    };
    let mut paths = vec![];
    catalog::walk(&batch.folder, true, &mut paths, &mut batch.warnings);
    let mut seen = HashSet::new();
    let paired: HashSet<_> = paths
        .iter()
        .filter(|(p, _)| media::kind(p) == Some(false))
        .map(|(p, _)| p.with_extension("").to_string_lossy().to_lowercase())
        .collect();
    for (i, (p, md)) in paths.iter().enumerate() {
        c.update(i, paths.len());
        if media::raw(p) {
            if !paired.contains(&p.with_extension("").to_string_lossy().to_lowercase()) {
                batch
                    .warnings
                    .push(format!("RAW only, left on source: {}", p.display()))
            }
            continue;
        }
        if md.len() == 0 {
            batch.warnings.push(format!("Empty file: {}", p.display()));
            continue;
        }
        let hash = match digest(p) {
            Ok(s) => s,
            Err(e) => {
                batch.warnings.push(format!("{} — {e}", p.display()));
                continue;
            }
        };
        if !seen.insert(hash.clone()) || duplicate(&db, md.len(), &hash)? {
            batch.skipped += 1;
            continue;
        }
        let info = media::info(p, md);
        batch.files.push(Candidate {
            path: p.clone(),
            bytes: md.len(),
            date: info.date.clone(),
            video: media::kind(p).unwrap_or(false),
            hash,
            info,
        })
    }
    batch.files.sort_by(|a, b| b.date.cmp(&a.date));
    Ok(batch)
}
fn unique() -> String {
    format!(
        "{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}
struct Stage(PathBuf);
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn place(
    folder: &Path,
    name: &Path,
    write: impl FnOnce(&mut File) -> Result<String>,
) -> Result<(PathBuf, String)> {
    let tmp = folder.join(format!(".{}.part", unique()));
    let mut file = OpenOptions::new().create_new(true).write(true).open(&tmp)?;
    let stage = Stage(tmp);
    let result = write(&mut file).and_then(|hash| {
        file.sync_all()?;
        Ok(hash)
    });
    drop(file);
    let hash = result?;
    ensure!(hash == digest(&stage.0)?, "Copy verification failed");
    let stem = name
        .file_stem()
        .context("Missing filename")?
        .to_string_lossy();
    let suffix = name
        .extension()
        .context("Missing extension")?
        .to_string_lossy();
    for i in 0..100000 {
        let dest = if i == 0 {
            folder.join(name.file_name().unwrap())
        } else {
            folder.join(format!("{stem} ({i}).{suffix}"))
        };
        // MoveFileW, unlike rename, refuses to replace an existing file.
        let r = unsafe {
            MoveFileW(
                &HSTRING::from(stage.0.as_os_str()),
                &HSTRING::from(dest.as_os_str()),
            )
        };
        match r {
            Ok(()) => return Ok((dest, hash)),
            Err(_) if dest.exists() => continue,
            Err(e) => return Err(e.into()),
        }
    }
    bail!("No free filename")
}
fn verified_copy(from: &Path, dir: &Path, expected: Option<&str>) -> Result<(PathBuf, String)> {
    place(dir, from, |out| {
        let mut input = File::open(from)?;
        let md = input.metadata()?;
        let mut buf = vec![0; 512 * 1024];
        let mut hash = Sha256::new();
        let mut bytes = 0;
        loop {
            let n = input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            bytes += n as u64;
            hash.update(&buf[..n]);
            out.write_all(&buf[..n])?;
        }
        let val = format!("{:x}", hash.finalize());
        ensure!(
            bytes == md.len() && bytes > 0 && expected.is_none_or(|s| s == val),
            "Source changed during import"
        );
        if let Ok(t) = md.modified() {
            let _ = out.set_modified(t);
        }
        Ok(val)
    })
}
fn commit(c: &Catalog, dest: &Source, file: &Candidate) -> Result<Option<i64>> {
    dest.check()?;
    let mut db = c.db()?;
    if duplicate(&db, file.bytes, &file.hash)? {
        return Ok(None);
    }
    let mut dir = dest.path.clone();
    for part in file.date[..10].split('-') {
        ensure!(
            part.chars().all(|ch| ch.is_ascii_digit()),
            "Invalid capture date"
        );
        dir.push(part);
        if !dir.exists() {
            fs::create_dir(&dir)?;
        }
        ensure!(
            catalog::regular(&fs::symlink_metadata(&dir)?) && dir.is_dir(),
            "Unsafe destination"
        );
    }
    // A previous attempt may have committed a verified file just before a database failure.
    let mut existing = None;
    let filename = file.path.file_name().context("Missing filename")?;
    let candidate = dir.join(filename);
    if candidate.is_file()
        && catalog::regular(&fs::symlink_metadata(&candidate)?)
        && fs::metadata(&candidate)?.len() == file.bytes
        && digest(&candidate)? == file.hash
    {
        existing = Some((candidate, file.hash.clone()));
    }
    let (path, hash) = match existing {
        Some(e) => e,
        None => verified_copy(&file.path, &dir, Some(&file.hash))?,
    };
    let tx = db.transaction()?;
    let id = catalog::save(
        &tx,
        dest,
        &path,
        &fs::metadata(&path)?,
        &file.info,
        Some(&hash),
    )?;
    tx.execute(
        "INSERT INTO imports(media,src) VALUES(?,?)",
        params![id, file.path.to_string_lossy()],
    )?;
    tx.commit()?;
    c.invalidate_library();
    Ok(Some(id))
}
pub fn import(c: &Catalog, batch: Batch, indexes: &[usize]) -> Result<String> {
    let _io = c.io.lock().unwrap();
    let dest = destination(c)?;
    ensure!(
        dest.path == batch.destination && media::serial(&batch.folder)? == batch.serial,
        "A drive changed. Scan the card again."
    );
    let files = indexes
        .iter()
        .map(|&i| batch.files.get(i).context("Unknown selection"))
        .collect::<Result<Vec<_>>>()?;
    let size = files.iter().map(|f| f.bytes).sum::<u64>();
    ensure!(
        media::free(&dest.path)? > size + 16_777_216,
        "Not enough free space on destination"
    );
    let mut copied = 0;
    let mut skipped = 0;
    let mut errors = vec![];
    for (i, f) in files.iter().enumerate() {
        c.update(i, files.len());
        match commit(c, &dest, f) {
            Ok(Some(_)) => copied += 1,
            Ok(None) => skipped += 1,
            Err(e) => errors.push(format!("{} — {e:#}", f.path.display())),
        }
    }
    *c.import.lock().unwrap() = None;
    if !errors.is_empty() {
        bail!(
            "{copied} verified, {} failed. Reopen Import to retry. {}",
            errors.len(),
            errors
                .iter()
                .take(12)
                .cloned()
                .collect::<Vec<_>>()
                .join(" · ")
        );
    }
    Ok(format!(
        "{copied} verified on disk · {skipped} already present · Cloud backup unverified"
    ))
}
fn export_folder(c: &Catalog, base: &Path) -> Result<()> {
    ensure!(base.is_dir(), "Choose an export folder");
    for s in c.sources()? {
        if s.path.is_dir() {
            ensure!(
                !canon(base)?.starts_with(canon(&s.path)?),
                "Choose a folder outside your photo library."
            );
        }
    }
    Ok(())
}
pub fn save_frame(
    c: &Catalog,
    dir: &Path,
    item: &catalog::Item,
    ms: u64,
    bytes: &[u8],
) -> Result<PathBuf> {
    let _io = c.io.lock().unwrap();
    export_folder(c, dir)?;
    item.verify()?;
    ensure!(media::kind(&item.path) == Some(true), "Choose a video");
    ensure!(
        bytes.len() < 64 * 1024 * 1024
            && bytes.starts_with(&[0xff, 0xd8])
            && bytes.ends_with(&[0xff, 0xd9]),
        "Unable to capture the frame"
    );
    let (w, h) = image::ImageReader::with_format(io::Cursor::new(bytes), image::ImageFormat::Jpeg)
        .into_dimensions()?;
    ensure!(w > 0 && h > 0, "Empty frame");
    let name = format!(
        "{} - {}ms.jpg",
        item.path.file_stem().unwrap_or_default().to_string_lossy(),
        ms
    );
    let (p, _) = place(dir, Path::new(&name), |out| {
        out.write_all(bytes)?;
        Ok(format!("{:x}", Sha256::digest(bytes)))
    })?;
    Ok(p)
}
#[derive(Clone, Copy, PartialEq)]
pub enum Export {
    Original,
    Edited,
    Book,
}
pub fn export(c: &Catalog, base: PathBuf, ids: &[i64], mode: Export) -> Result<String> {
    let book = mode == Export::Book;
    let _io = c.io.lock().unwrap();
    ensure!(!ids.is_empty(), "Choose photos to export");
    export_folder(c, &base)?;
    let db = c.db()?;
    let mut items = vec![];
    let mut errors = vec![];
    for &id in ids {
        let f = Catalog::item(&db, id)?;
        if let Err(e) = f.verify() {
            errors.push(e.to_string())
        } else if book && media::kind(&f.path) == Some(true) {
            errors.push(format!("Video needs a still frame: {}", f.path.display()))
        } else {
            items.push(f)
        }
    }
    if !errors.is_empty() {
        bail!(
            "Export paused. {} items need attention. {}",
            errors.len(),
            errors
                .iter()
                .take(12)
                .cloned()
                .collect::<Vec<_>>()
                .join(" · ")
        );
    }
    let dir = base.join(format!(
        "Photos {}",
        chrono::Local::now().format("%Y-%m-%d %H%M%S-%3f")
    ));
    fs::create_dir(&dir)?;
    for (i, it) in items.iter().enumerate() {
        c.update(i, items.len());
        let op = || -> Result<()> {
            it.verify()?;
            let apply_edits = mode != Export::Original && it.edit.is_some();
            if apply_edits
                || book
                    && (it.size > 15_000_000
                        || !matches!(media::ext(&it.path).as_str(), "jpg" | "jpeg"))
            {
                let mut img = media::bitmap(&it.path, it.orient, u32::MAX)?;
                if let Some(recipe) = &it.edit {
                    img = crate::edits::Edit::parse(recipe)?.render(c, img, false)?;
                }
                it.verify()?;
                for q in [95, 91, 87, 82, 76, 70, 60, 50] {
                    let data = media::jpeg(&img, q)?;
                    if !book || data.len() <= 15_000_000 {
                        place(&dir, &it.path.with_extension("jpg"), |out| {
                            out.write_all(&data)?;
                            let _ = out.set_modified(fs::metadata(&it.path)?.modified()?);
                            Ok(format!("{:x}", Sha256::digest(&data)))
                        })?;
                        return Ok(());
                    }
                }
                bail!("Cannot fit 15 MB at native resolution")
            } else {
                verified_copy(&it.path, &dir, None)?;
            }
            Ok(())
        };
        op().with_context(|| {
            format!(
                "Export incomplete. {i} files saved in {}. Stopped at {}",
                dir.display(),
                it.path.display()
            )
        })?;
    }
    Ok(format!(
        "Exported {} files to {}",
        items.len(),
        dir.display()
    ))
}
