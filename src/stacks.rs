//! Similar shots are a view over existing IDs. Only the small visual descriptors are
//! cached. Reconstruct membership from the current timeline after imports/date changes.
use crate::{
    catalog::{Catalog, Item},
    media,
};
use anyhow::{Result, ensure};
use rusqlite::{Row, params};
use serde::Serialize;

const SIDE: u32 = 12;
const CHANNELS: usize = (SIDE * SIDE * 3) as usize;
const MAX_RUN: usize = 48;
const MAX_GAP: i64 = 30;
const MAX_SPAN: i64 = 90;
type Group = Vec<i64>;

#[derive(Default, Serialize)]
pub struct Plan {
    pub groups: Vec<Group>,
    pub pending: Vec<Group>,
}
#[derive(Default, Serialize)]
pub struct Results {
    pub groups: Vec<Group>,
    pub skipped: usize,
}

struct Shot {
    id: i64,
    day: String,
    time: i64,
    ratio: f64,
    available: bool,
    pixels: Option<Vec<u8>>,
}

const SHOTS: &str = "SELECT m.id, substr(coalesce(m.custom,m.date),1,10),
    unixepoch(coalesce(m.custom,m.date)), m.w,m.h, m.kind=0 AND m.status='', s.rgb
    FROM media m LEFT JOIN stack_features s ON m.id=s.media AND m.stamp=s.stamp
    AND m.bytes=s.bytes AND s.version=1";

fn shot(row: &Row<'_>) -> rusqlite::Result<Shot> {
    let w = row.get::<_, u32>(3)?;
    let h = row.get::<_, u32>(4)?;
    let time = row.get::<_, Option<i64>>(2)?;
    Ok(Shot {
        id: row.get(0)?,
        day: row.get(1)?,
        time: time.unwrap_or_default(),
        ratio: w as f64 / h.max(1) as f64,
        available: row.get::<_, bool>(5)? && time.is_some() && w > 0 && h > 0,
        pixels: row
            .get::<_, Option<Vec<u8>>>(6)?
            .filter(|v| v.len() == CHANNELS),
    })
}

fn neighbors(a: &Shot, b: &Shot) -> bool {
    a.available
        && b.available
        && a.day == b.day
        && (a.time - b.time).abs() <= MAX_GAP
        && (a.ratio / b.ratio - 1.).abs() < 0.05
}

fn descriptor(item: &Item, c: &Catalog) -> Result<Vec<u8>> {
    let cache = item.original_cache(c, 520);
    let image = if cache.is_file() {
        media::bitmap(&cache, 1, 120).or_else(|_| read_original(item))?
    } else {
        read_original(item)?
    };
    Ok(
        image::imageops::resize(&image, SIDE, SIDE, image::imageops::FilterType::Triangle)
            .into_raw(),
    )
}
fn read_original(item: &Item) -> Result<image::RgbImage> {
    item.verify()?;
    ensure!(
        media::kind(&item.path) == Some(false),
        "Expected a still photo"
    );
    media::stack_preview(&item.path, item.orient)
}

// Compare the spatial distribution of brightness as well as the RGB differences.
// Correlation tolerates exposure changes. The color and error checks reject scenes
// with the same rough horizon but different subjects. Flat images require near identity.
fn looks_alike(a: &[u8], b: &[u8], seconds: i64) -> bool {
    let (mut x, mut y, mut xx, mut yy, mut xy, mut delta) = (0., 0., 0., 0., 0., 0.);
    for (p, q) in a.chunks_exact(3).zip(b.chunks_exact(3)) {
        let luma = |s: &[u8]| s[0] as f64 * 0.299 + s[1] as f64 * 0.587 + s[2] as f64 * 0.114;
        let (u, v) = (luma(p), luma(q));
        x += u;
        y += v;
        xx += u * u;
        yy += v * v;
        xy += u * v;
        for i in 0..3 {
            delta += p[i].abs_diff(q[i]) as f64
        }
    }
    let n = (SIDE * SIDE) as f64;
    let error = delta / CHANNELS as f64;
    let contrast = ((xx - x * x / n).max(0.) * (yy - y * y / n).max(0.)).sqrt();
    if contrast < n * 25. {
        return error <= 2.5;
    }
    let score = (xy - x * y / n) / contrast;
    let (min_corr, max_error) = if seconds <= 6 {
        (0.77, 25.)
    } else {
        (0.86, 20.)
    };
    score >= min_corr && error <= max_error
}
fn matched(a: &Shot, b: &Shot) -> bool {
    let gap = (a.time - b.time).abs();
    gap <= MAX_SPAN
        && a.pixels
            .as_ref()
            .zip(b.pixels.as_ref())
            .is_some_and(|(p, q)| looks_alike(p, q, gap))
}

fn group(run: &[Shot], out: &mut Vec<Group>) {
    let mut start = 0;
    while start < run.len() {
        let mut end = start + 1;
        // A slow pan can make every adjacent pair similar. Anchor the whole stack
        // to its first frame as well, so the composition cannot drift indefinitely.
        while end < run.len()
            && neighbors(&run[end - 1], &run[end])
            && matched(&run[start], &run[end])
            && (end == start + 1 || matched(&run[end - 1], &run[end]))
        {
            end += 1;
        }
        if end - start >= 2 {
            out.push(run[start..end].iter().map(|s| s.id).collect())
        }
        start = end;
    }
}
fn schedule(run: &[Shot], out: &mut Plan) {
    if run.len() < 2 {
        return;
    }
    if run.iter().all(|s| s.pixels.is_some()) {
        group(run, &mut out.groups);
    } else {
        out.pending.push(run.iter().map(|s| s.id).collect())
    }
}

pub fn plan(c: &Catalog) -> Result<Plan> {
    let db = c.db()?;
    let mut query = db.prepare_cached(&format!(
        "{SHOTS} ORDER BY coalesce(m.custom,m.date) DESC,m.id DESC"
    ))?;
    let mut out = Plan::default();
    let mut run: Vec<Shot> = Vec::new();
    for row in query.query_map([], shot)? {
        let frame = row?;
        if run.len() >= MAX_RUN || run.last().is_some_and(|p| !neighbors(p, &frame)) {
            schedule(&run, &mut out);
            run.clear();
        }
        run.push(frame);
    }
    schedule(&run, &mut out);
    Ok(out)
}

pub fn analyze(c: &Catalog, runs: &[Group]) -> Result<Results> {
    ensure!(
        runs.iter().map(Vec::len).sum::<usize>() <= MAX_RUN,
        "Too many photos"
    );
    let mut frames_by_run: Vec<Vec<Shot>> = Vec::with_capacity(runs.len());
    let mut missing: Vec<(usize, usize, Item)> = Vec::new();
    {
        let db = c.db()?;
        let mut query = db.prepare_cached(&format!("{SHOTS} WHERE m.id=?"))?;
        for (ri, ids) in runs.iter().enumerate() {
            let mut run = Vec::with_capacity(ids.len());
            for (fi, &id) in ids.iter().enumerate() {
                let frame = query.query_row([id], shot)?;
                if frame.available && frame.pixels.is_none() {
                    let item = Catalog::item(&db, id)?;
                    missing.push((ri, fi, item));
                }
                run.push(frame);
            }
            frames_by_run.push(run);
        }
    }
    // Decode missing descriptors outside any DB handle and in parallel when batching.
    let mut out = Results::default();
    let mut writes: Vec<(i64, i64, u64, Vec<u8>)> = Vec::with_capacity(missing.len());
    if missing.len() >= 3 {
        let threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 4))
            .unwrap_or(3)
            .min(missing.len());
        let chunk_size = missing.len().div_ceil(threads);
        let computed: Vec<Vec<(usize, usize, i64, i64, u64, Result<Vec<u8>>)>> =
            std::thread::scope(|scope| {
                let handles: Vec<_> = missing
                    .chunks(chunk_size)
                    .map(|chunk| {
                        scope.spawn(move || {
                            media::com_init();
                            chunk
                                .iter()
                                .map(|(ri, fi, item)| {
                                    (*ri, *fi, item.id, item.stamp, item.size, descriptor(item, c))
                                })
                                .collect::<Vec<_>>()
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .map(|h| h.join().unwrap_or_default())
                    .collect()
            });
        for batch in computed {
            for (ri, fi, id, stamp, size, res) in batch {
                match res {
                    Ok(v) => {
                        writes.push((id, stamp, size, v.clone()));
                        frames_by_run[ri][fi].pixels = Some(v);
                    }
                    Err(_) => out.skipped += 1,
                }
            }
        }
    } else {
        for (ri, fi, item) in missing {
            match descriptor(&item, c) {
                Ok(v) => {
                    writes.push((item.id, item.stamp, item.size, v.clone()));
                    frames_by_run[ri][fi].pixels = Some(v);
                }
                Err(_) => out.skipped += 1,
            }
        }
    }
    for run in &frames_by_run {
        group(run, &mut out.groups);
    }
    // Decoding can take time on an external drive. Never hold a write lock during it.
    if !writes.is_empty() {
        let mut db = c.db()?;
        let tx = db.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR REPLACE INTO stack_features(media,stamp,bytes,version,rgb)
                 SELECT id,stamp,bytes,1,? FROM media WHERE id=? AND stamp=? AND bytes=?",
            )?;
            for (id, stamp, size, rgb) in writes {
                stmt.execute(params![rgb, id, stamp, size as i64])?;
            }
        }
        tx.commit()?;
    }
    Ok(out)
}
