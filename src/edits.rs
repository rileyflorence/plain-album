//! Catalog-only adjustments. Every render starts with an upright, unedited source.
use crate::{
    catalog::{Catalog, Item},
    media,
};
use anyhow::{Context, Result, ensure};
use image::{RgbImage, imageops};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Edit {
    turns: u8,
    flip: bool,
    // Clockwise tenths of a degree, then normalized x, y, width and height.
    angle: i16,
    crop: [f64; 4],
    exposure: i16, // hundredths of a stop
    contrast: i16,
    highlights: i16,
    shadows: i16,
    warmth: i16,
    saturation: i16,
    vibrance: i16,
    sharpness: i16,
    mono: bool,
}
impl Default for Edit {
    fn default() -> Self {
        Self {
            turns: 0,
            flip: false,
            angle: 0,
            crop: [0., 0., 1., 1.],
            exposure: 0,
            contrast: 0,
            highlights: 0,
            shadows: 0,
            warmth: 0,
            saturation: 0,
            vibrance: 0,
            sharpness: 0,
            mono: false,
        }
    }
}

impl Edit {
    fn validate(&self) -> Result<()> {
        let [x, y, w, h] = self.crop;
        ensure!(
            x >= 0. && y >= 0. && w >= 0.01 && h >= 0.01 && x + w <= 1.000001 && y + h <= 1.000001,
            "Invalid crop"
        );
        ensure!(
            self.turns < 4
                && (-150..=150).contains(&self.angle)
                && (-200..=200).contains(&self.exposure)
                && (0..=100).contains(&self.sharpness)
                && [
                    self.contrast,
                    self.highlights,
                    self.shadows,
                    self.warmth,
                    self.saturation,
                    self.vibrance
                ]
                .iter()
                .all(|x| (-100..=100).contains(x)),
            "Invalid adjustment"
        );
        Ok(())
    }
    pub fn parse(recipe: &str) -> Result<Self> {
        let edit: Self = serde_json::from_str(recipe)?;
        edit.validate()?;
        Ok(edit)
    }
    fn info(&self, recipe: &str, w: u32, h: u32) -> Value {
        let aspect = w.max(1) as f64 / h.max(1) as f64;
        let aspect = if self.turns % 2 == 1 {
            1. / aspect
        } else {
            aspect
        };
        json!({"tag":tag(recipe), "aspect":aspect*self.crop[2]/self.crop[3]})
    }

    // Undo the crop scale before decoding a preview so a small crop stays sharp.
    pub fn decode_limit(&self, limit: u32) -> u32 {
        ((limit as f64 / self.crop[2].min(self.crop[3])).ceil() as u32).min(32000)
    }
    pub fn apply(&self, mut img: RgbImage) -> RgbImage {
        img = match self.turns {
            1 => imageops::rotate90(&img),
            2 => {
                imageops::rotate180_in_place(&mut img);
                img
            }
            3 => imageops::rotate270(&img),
            _ => img,
        };
        if self.flip {
            imageops::flip_horizontal_in_place(&mut img)
        }
        if self.angle != 0 || self.crop != [0., 0., 1., 1.] {
            img = self.frame(&img);
        }
        self.tone(&mut img);
        if self.sharpness > 0 {
            sharpen(&mut img, self.sharpness as f32 / 100.);
        }
        img
    }
    fn frame(&self, img: &RgbImage) -> RgbImage {
        let (w, h) = img.dimensions();
        let [x, y, cw, ch] = self.crop;
        let (s, c) = (self.angle as f64 / 10.).to_radians().sin_cos();
        let (fw, fh) = (w as f64, h as f64);
        // Largest centered rectangle with the original aspect that has no empty corners.
        let scale = 1. / (c + s.abs() * (fw / fh).max(fh / fw));
        let ow = (cw * fw * scale).round().max(1.) as u32;
        let oh = (ch * fh * scale).round().max(1.) as u32;
        if self.angle == 0 {
            let left = ((x * fw).round() as u32).min(w - ow);
            let top = ((y * fh).round() as u32).min(h - oh);
            return imageops::crop_imm(img, left, top, ow, oh).to_image();
        }
        // Inverse rotation around pixel centers, sampling just the final crop once.
        // Affine step constants avoid per-pixel multiplications and bounds checks.
        let src_raw = img.as_raw();
        let src_stride = w as usize * 3;
        let max_x = fw - 1.0;
        let max_y = fh - 1.0;
        let w_max = w as usize - 1;
        let h_max = h as usize - 1;
        let du = cw * fw * scale / ow as f64;
        let dv = ch * fh * scale / oh as f64;
        let u0 = (x - 0.5) * fw * scale + 0.5 * du;
        let v0 = (y - 0.5) * fh * scale + 0.5 * dv;
        let cx = max_x * 0.5;
        let cy = max_y * 0.5;
        let dpx_i = c * du;
        let dpy_i = -s * du;
        let dpx_j = s * dv;
        let dpy_j = c * dv;
        let px_origin = c * u0 + s * v0 + cx;
        let py_origin = c * v0 - s * u0 + cy;

        let out_stride = ow as usize * 3;
        let mut out = vec![0u8; out_stride * oh as usize];
        let process_rows = |dst: &mut [u8], y_start: usize| {
            let rows = dst.len() / out_stride;
            for r in 0..rows {
                let j = (y_start + r) as f64;
                let mut px = px_origin + j * dpx_j;
                let mut py = py_origin + j * dpy_j;
                let row_dst = &mut dst[r * out_stride..(r + 1) * out_stride];
                for i in 0..ow as usize {
                    let cpx = px.clamp(0.0, max_x);
                    let cpy = py.clamp(0.0, max_y);
                    let a = cpx as usize;
                    let b = cpy as usize;
                    let right = if a < w_max { a + 1 } else { w_max };
                    let down = if b < h_max { b + 1 } else { h_max };
                    let dx = (cpx - a as f64) as f32;
                    let dy = (cpy - b as f64) as f32;
                    let idx_dx = 1.0 - dx;
                    let idx_dy = 1.0 - dy;
                    let row_top = b * src_stride;
                    let row_bot = down * src_stride;
                    let tl = row_top + a * 3;
                    let tr = row_top + right * 3;
                    let bl = row_bot + a * 3;
                    let br = row_bot + right * 3;
                    let o = i * 3;
                    for k in 0..3 {
                        let top = src_raw[tl + k] as f32 * idx_dx + src_raw[tr + k] as f32 * dx;
                        let bot = src_raw[bl + k] as f32 * idx_dx + src_raw[br + k] as f32 * dx;
                        row_dst[o + k] = (top * idx_dy + bot * dy + 0.5) as u8;
                    }
                    px += dpx_i;
                    py += dpy_i;
                }
            }
        };
        if (ow as usize) * (oh as usize) >= 600_000 {
            let threads = std::thread::available_parallelism()
                .map(|n| n.get().clamp(2, 6))
                .unwrap_or(4);
            let rows_per = (oh as usize).div_ceil(threads);
            let chunk_bytes = rows_per * out_stride;
            std::thread::scope(|scope| {
                for (t, chunk) in out.chunks_mut(chunk_bytes).enumerate() {
                    let y_start = t * rows_per;
                    scope.spawn(move || process_rows(chunk, y_start));
                }
            });
        } else {
            process_rows(&mut out, 0);
        }
        RgbImage::from_raw(ow, oh, out).unwrap()
    }

    fn tone(&self, img: &mut RgbImage) {
        if !self.mono
            && [
                self.exposure,
                self.contrast,
                self.shadows,
                self.highlights,
                self.warmth,
                self.saturation,
                self.vibrance,
            ]
            .iter()
            .all(|&v| v == 0)
        {
            return;
        }
        // Approximate gamma-corrected exposure. Weight the two ends of the
        // luminance curve separately and preserve neutral colors under vibrance.
        let exposure = 2f32.powf(self.exposure as f32 / 220.);
        let contrast = 2f32.powf(self.contrast as f32 / 100.);
        let temp = self.warmth as f32 * 0.002;
        let (sh, hi) = (self.shadows as f32 * 0.01, self.highlights as f32 * 0.01);
        let sat = 1. + self.saturation as f32 * 0.01;
        let vib = self.vibrance as f32 * 0.01;
        let mono = self.mono;
        let r_gain = exposure * (1. + temp);
        let b_gain = exposure * (1. - temp);
        let mut r_lut = [0f32; 256];
        let mut g_lut = [0f32; 256];
        let mut b_lut = [0f32; 256];
        for i in 0..256 {
            let v = i as f32;
            r_lut[i] = v * r_gain;
            g_lut[i] = v * exposure;
            b_lut[i] = v * b_gain;
        }
        let inv255 = 1.0f32 / 255.0;
        let cs = contrast * sat;
        let apply_slice = |buf: &mut [u8]| {
            for p in buf.chunks_exact_mut(3) {
                let r = r_lut[p[0] as usize];
                let g = g_lut[p[1] as usize];
                let b = b_lut[p[2] as usize];
                let lum = r * 0.2126 + g * 0.7152 + b * 0.0722;
                let l = (lum * inv255).clamp(0., 1.);
                let one_m_l = 1. - l;
                let adjust = sh * one_m_l * one_m_l * (l * 5.).min(1.) + hi * l * l;
                let mid = (lum - 118.) * contrast + 118. + adjust * 90.;
                if mono {
                    let v = (mid + 0.5) as u8;
                    p[0] = v;
                    p[1] = v;
                    p[2] = v;
                } else {
                    let chroma = (r.max(g).max(b) - r.min(g).min(b)) * inv255;
                    let factor = cs * (1. + vib * (1. - chroma).max(0.));
                    p[0] = (mid + (r - lum) * factor + 0.5) as u8;
                    p[1] = (mid + (g - lum) * factor + 0.5) as u8;
                    p[2] = (mid + (b - lum) * factor + 0.5) as u8;
                }
            }
        };
        let raw = img.as_mut();
        if raw.len() >= 600_000 * 3 {
            let threads = std::thread::available_parallelism()
                .map(|n| n.get().clamp(2, 6))
                .unwrap_or(4);
            let pixels_per = (raw.len() / 3).div_ceil(threads);
            let chunk_bytes = pixels_per * 3;
            std::thread::scope(|scope| {
                for chunk in raw.chunks_mut(chunk_bytes) {
                    scope.spawn(move || apply_slice(chunk));
                }
            });
        } else {
            apply_slice(raw);
        }
    }
}

fn sharpen(img: &mut RgbImage, amount: f32) {
    let (w, h) = img.dimensions();
    if w < 3 || h < 3 {
        return;
    }
    // Three rows of the unmodified input are enough for this unsharp mask.
    let stride = w as usize * 3;
    let bytes = img.as_mut();
    let mut above = bytes[..stride].to_vec();
    let mut row = bytes[stride..2 * stride].to_vec();
    let gain = amount * 1.6;
    for y in 1..h as usize - 1 {
        let (prefix, below) = bytes.split_at_mut((y + 1) * stride);
        let dst = &mut prefix[y * stride..];
        for i in 3..stride - 3 {
            let c = row[i] as f32;
            let mean =
                (above[i] as f32 + below[i] as f32 + row[i - 3] as f32 + row[i + 3] as f32) * 0.25;
            dst[i] = (c + (c - mean) * gain + 0.5) as u8;
        }
        std::mem::swap(&mut above, &mut row);
        row.copy_from_slice(&below[..stride]);
    }
}

fn enhance(img: &RgbImage) -> Value {
    let mut histogram = [0u32; 256];
    for p in img.pixels() {
        let [r, g, b] = p.0.map(u32::from);
        histogram[((54 * r + 183 * g + 19 * b) >> 8) as usize] += 1;
    }
    let percentile = |percent: u64| {
        let target = (img.width() as u64 * img.height() as u64 * percent).div_ceil(100);
        let mut count = 0;
        histogram
            .iter()
            .position(|&n| {
                count += n as u64;
                count >= target
            })
            .unwrap_or(255) as f64
    };
    let (low, mid, high) = (percentile(5), percentile(50), percentile(95));
    let ev = (220. * (118. / mid.max(10.)).log2() * 0.42).clamp(-50., 65.);
    let bright = high * 2f64.powf(ev / 220.);
    json!({"exposure":ev.round() as i16,
        "contrast": ((215.-(high-low))*0.16).clamp(0.,24.).round() as i16,
        "shadows": ((48.-low)*0.65).clamp(0.,28.).round() as i16,
        "highlights": ((222.-bright)*0.65).clamp(-35.,0.).round() as i16,
        "vibrance":12, "saturation":0})
}
pub fn tag(recipe: &str) -> String {
    format!("{:x}", Sha256::digest(recipe.as_bytes()))[..20].to_string()
}
pub fn library(db: &rusqlite::Connection) -> Result<Value> {
    let mut stmt = db.prepare_cached("SELECT e.media,e.recipe,m.w,m.h FROM edits e JOIN media m ON m.id=e.media AND m.stamp=e.stamp AND m.bytes=e.bytes")?;
    let mut rows = stmt.query([])?;
    let mut entries = serde_json::Map::new();
    while let Some(row) = rows.next()? {
        let recipe: String = row.get(1)?;
        let edit = Edit::parse(&recipe)?;
        entries.insert(
            row.get::<_, i64>(0)?.to_string(),
            edit.info(&recipe, row.get(2)?, row.get(3)?),
        );
    }
    Ok(Value::Object(entries))
}

// Only the open editor holds an unedited, screen-sized working copy. Dragging
// a slider never rereads the file or writes interim changes to the catalog.
pub struct Session {
    token: u64,
    item: Item,
    dimensions: (u32, u32),
    preview: RgbImage,
    small: RgbImage,
}
static NEXT: AtomicU64 = AtomicU64::new(1);
pub fn begin(c: &Catalog, id: i64, stamp: i64) -> Result<Value> {
    // Track open order via an atomic sequence so a slow decode never overwrites a
    // newer open and we never hold the editor mutex across disk I/O or decode.
    let seq = c.editor_seq.fetch_add(1, Ordering::SeqCst) + 1;
    let item = {
        let db = c.db()?;
        Catalog::item(&db, id)?
    };
    ensure!(
        item.stamp == stamp && media::kind(&item.path) == Some(false),
        "Choose an available, unchanged photo"
    );
    item.verify()?;
    let edit = item
        .edit
        .as_deref()
        .map(Edit::parse)
        .transpose()?
        .unwrap_or_default();
    let (preview, dimensions) = media::edit_source(&item.path, item.orient)?;
    let scale = (840. / preview.width().max(preview.height()) as f64).min(1.);
    let side = |d: u32| (d as f64 * scale).round().max(1.) as u32;
    let small = if scale < 1. {
        imageops::resize(
            &preview,
            side(preview.width()),
            side(preview.height()),
            imageops::FilterType::Triangle,
        )
    } else {
        preview.clone()
    };
    let token = NEXT.fetch_add(1, Ordering::Relaxed);
    let out = json!({"token":token,"edit":edit,"base":Edit::default(),"auto":enhance(&small),"width":dimensions.0,"height":dimensions.1});
    let mut slot = c.editor.lock().unwrap();
    if c.editor_seq.load(Ordering::SeqCst) == seq {
        *slot = Some(Arc::new(Session {
            token,
            item,
            dimensions,
            preview,
            small,
        }));
    }
    Ok(out)
}
fn session(c: &Catalog, token: u64) -> Result<Arc<Session>> {
    c.editor
        .lock()
        .unwrap()
        .as_ref()
        .filter(|s| s.token == token)
        .cloned()
        .context("Reopen the photo to edit it")
}
pub fn end(c: &Catalog, token: u64) {
    let mut lock = c.editor.lock().unwrap();
    if lock.as_ref().is_some_and(|s| s.token == token) {
        *lock = None;
    }
}
#[derive(Deserialize)]
pub struct Preview {
    edit: Edit,
    quick: bool,
}
pub fn preview(c: &Catalog, token: u64, req: Preview) -> Result<Vec<u8>> {
    let s = session(c, token)?;
    req.edit.validate()?;
    let img = if req.quick { &s.small } else { &s.preview };
    media::jpeg(
        &req.edit.apply(img.clone()),
        if req.quick { 86 } else { 95 },
    )
}
/// Zero-JPEG-overhead RGBA render for interactive slider frames drawn directly
/// onto `<canvas>` via `putImageData`.
pub fn preview_raw(c: &Catalog, token: u64, req: Preview) -> Result<(u32, u32, Vec<u8>)> {
    let s = session(c, token)?;
    req.edit.validate()?;
    let img = if req.quick { &s.small } else { &s.preview };
    let out = req.edit.apply(img.clone());
    let (w, h) = out.dimensions();
    let raw = out.as_raw();
    let mut rgba = vec![255u8; (w as usize) * (h as usize) * 4];
    for (src, dst) in raw.chunks_exact(3).zip(rgba.chunks_exact_mut(4)) {
        dst[0] = src[0];
        dst[1] = src[1];
        dst[2] = src[2];
    }
    Ok((w, h, rgba))
}
pub fn save(c: &Catalog, token: u64, edit: Edit) -> Result<Value> {
    edit.validate()?;
    let s = session(c, token)?;
    let mut db = c.db()?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let mut item = Catalog::item(&tx, s.item.id)?;
    ensure!(
        item.stamp == s.item.stamp && item.size == s.item.size && item.edit == s.item.edit,
        "Photo changed during editing. Reopen it and try again."
    );
    item.verify()?;
    let mut saved_recipe: Option<String> = None;
    let result = if edit == Edit::default() {
        tx.execute("DELETE FROM edits WHERE media=?", [item.id])?;
        Value::Null
    } else {
        let recipe = serde_json::to_string(&edit)?;
        tx.execute(
            "INSERT OR REPLACE INTO edits(media,stamp,bytes,recipe) VALUES(?,?,?,?)",
            params![item.id, item.stamp, item.size as i64, recipe],
        )?;
        // The Windows decoder can supply dimensions even when EXIF lacks them.
        let (w, h) = s.dimensions;
        tx.execute(
            "UPDATE media SET w=?,h=? WHERE id=? AND (w<>? OR h<>?)",
            params![w, h, item.id, w, h],
        )?;
        let info = edit.info(&recipe, w, h);
        saved_recipe = Some(recipe);
        info
    };
    tx.commit()?;
    drop(db);
    c.invalidate_library();
    // When no crop/straighten requires decoding beyond 2000px, reuse the already
    // decoded 2000px working copy to populate both edited preview caches immediately.
    if let Some(recipe) = saved_recipe
        && edit.crop == [0., 0., 1., 1.]
        && edit.angle == 0
    {
        item.edit = Some(recipe);
        let adjusted = edit.apply(s.preview.clone());
        let side = adjusted.width().max(adjusted.height());
        let write_cache = |img: &RgbImage, width: u32, q: u8| {
            if let Ok(bytes) = media::jpeg(img, q) {
                let cache = item.cache(c, width);
                let tmp = cache.with_extension(format!(
                    "save-{}.tmp",
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                if std::fs::write(&tmp, &bytes).is_ok() {
                    let _ = std::fs::rename(tmp, &cache);
                }
                c.preview_cache.insert(cache, Arc::new(bytes));
            }
        };
        write_cache(&adjusted, 2000, 93);
        if side > 520 {
            let dim = |n: u32| ((n as f64 * 520. / side as f64).round() as u32).max(1);
            let thumb = imageops::resize(
                &adjusted,
                dim(adjusted.width()),
                dim(adjusted.height()),
                imageops::FilterType::Triangle,
            );
            write_cache(&thumb, 520, 85);
        } else {
            write_cache(&adjusted, 520, 85);
        }
    }
    end(c, token);
    Ok(result)
}
