//! Catalog-only adjustments. Every render starts with an upright, unedited source.
use crate::{
    catalog::{Catalog, Item},
    grading::{self, ColorWheel, CubeLut, MatchLook, PresetRecipe},
    media,
};
use anyhow::{Context, Result, bail, ensure};
use image::{RgbImage, imageops};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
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
    // Grading. Recipes saved before these fields existed render exactly as before.
    tint: i16,
    fade: i16,
    grain: i16,
    grade_shadows: ColorWheel,
    grade_midtones: ColorWheel,
    grade_highlights: ColorWheel,
    look: String,
    look_strength: i16,
    match_look: Option<MatchLook>,
    match_tone: i16,
    custom_lut: Option<String>,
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
            tint: 0,
            fade: 0,
            grain: 0,
            grade_shadows: ColorWheel::default(),
            grade_midtones: ColorWheel::default(),
            grade_highlights: ColorWheel::default(),
            look: String::new(),
            look_strength: 100,
            match_look: None,
            match_tone: 100,
            custom_lut: None,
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
            self.turns < 4 && (-150..=150).contains(&self.angle),
            "Invalid adjustment"
        );
        self.color().validate()
    }
    // Everything except the geometry.
    fn color(&self) -> PresetRecipe {
        PresetRecipe {
            exposure: self.exposure,
            contrast: self.contrast,
            highlights: self.highlights,
            shadows: self.shadows,
            warmth: self.warmth,
            tint: self.tint,
            saturation: self.saturation,
            vibrance: self.vibrance,
            sharpness: self.sharpness,
            mono: self.mono,
            fade: self.fade,
            grain: self.grain,
            grade_shadows: self.grade_shadows,
            grade_midtones: self.grade_midtones,
            grade_highlights: self.grade_highlights,
            look: self.look.clone(),
            look_strength: self.look_strength,
            match_look: self.match_look.clone(),
            match_tone: self.match_tone,
            custom_lut: self.custom_lut.clone(),
        }
    }
    /// Apply a preset's color without touching crop, rotation or flip.
    fn with_color(self, c: PresetRecipe) -> Self {
        Self {
            turns: self.turns,
            flip: self.flip,
            angle: self.angle,
            crop: self.crop,
            exposure: c.exposure,
            contrast: c.contrast,
            highlights: c.highlights,
            shadows: c.shadows,
            warmth: c.warmth,
            tint: c.tint,
            saturation: c.saturation,
            vibrance: c.vibrance,
            sharpness: c.sharpness,
            mono: c.mono,
            fade: c.fade,
            grain: c.grain,
            grade_shadows: c.grade_shadows,
            grade_midtones: c.grade_midtones,
            grade_highlights: c.grade_highlights,
            look: c.look,
            look_strength: c.look_strength,
            match_look: c.match_look,
            match_tone: c.match_tone,
            custom_lut: c.custom_lut,
        }
    }
    fn normalize(&mut self) {
        let mut color = self.color();
        color.normalize();
        *self = std::mem::take(self).with_color(color);
    }
    /// Without grading, `apply` takes the original tone path bit for bit.
    pub fn has_grading(&self) -> bool {
        self.grain > 0 || self.color().grades_color()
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
    /// Every edit except one with an imported LUT renders without the catalog.
    #[cfg(test)]
    pub fn apply(&self, img: RgbImage) -> RgbImage {
        self.apply_with_lut(img, false, None)
    }
    /// Renders the edit, fetching its imported LUT when it has one.
    pub fn render(&self, c: &Catalog, img: RgbImage, quick: bool) -> Result<RgbImage> {
        let lut = load_custom_lut(c, self)?;
        Ok(self.apply_with_lut(img, quick, lut.as_deref()))
    }
    /// `quick` trades a little color precision for speed in drafts and swatches.
    pub fn apply_with_lut(
        &self,
        mut img: RgbImage,
        quick: bool,
        custom_lut: Option<&CubeLut>,
    ) -> RgbImage {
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
        if self.has_grading() {
            let color = self.color();
            if color.grades_color() {
                grading::render(&mut img, &color, quick, custom_lut);
            } else {
                self.tone(&mut img);
            }
            grading::apply_grain(&mut img, self.grain);
        } else {
            self.tone(&mut img);
        }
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
pub fn library(db: &Connection) -> Result<Value> {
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

// Each saved edit holds its whole recipe, so presets can change or go at any time.
#[derive(Serialize)]
pub struct Preset {
    id: i64,
    name: String,
    category: String,
    recipe: PresetRecipe,
}
const PRESETS: &str = "SELECT id,name,category,recipe FROM presets";
fn preset_row(row: &rusqlite::Row) -> rusqlite::Result<(i64, String, String, String)> {
    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
}
fn preset((id, name, category, recipe): (i64, String, String, String)) -> Result<Preset> {
    let recipe: PresetRecipe = serde_json::from_str(&recipe)?;
    recipe.validate()?;
    Ok(Preset {
        id,
        name,
        category,
        recipe,
    })
}
fn preset_name(name: &str) -> Result<&str> {
    let name = name.trim();
    ensure!(
        (1..=60).contains(&name.chars().count()),
        "Choose a preset name (1–60 characters)."
    );
    Ok(name)
}
fn find_preset(db: &Connection, id: i64) -> Result<Preset> {
    preset(
        db.prepare_cached(&format!("{PRESETS} WHERE id=?"))?
            .query_row([id], preset_row)
            .context("Unknown preset")?,
    )
}
pub fn list_presets(db: &Connection) -> Result<Vec<Preset>> {
    let mut stmt = db.prepare_cached(&format!("{PRESETS} ORDER BY id DESC"))?;
    let rows = stmt
        .query_map([], preset_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    // An unreadable preset must not keep photos from opening in the editor.
    Ok(rows.into_iter().filter_map(|r| preset(r).ok()).collect())
}
pub fn save_preset(db: &Connection, name: &str, mut recipe: PresetRecipe) -> Result<Preset> {
    recipe.validate()?;
    recipe.normalize();
    if let Some(sha) = &recipe.custom_lut {
        let known: bool = db
            .prepare_cached("SELECT EXISTS(SELECT 1 FROM lut_blobs WHERE sha=?)")?
            .query_row([sha], |r| r.get(0))?;
        ensure!(known, "Import this LUT again");
    }
    db.execute(
        "INSERT INTO presets(name,recipe) VALUES(?,?)",
        params![preset_name(name)?, serde_json::to_string(&recipe)?],
    )
    .context("Please choose a different preset name")?;
    find_preset(db, db.last_insert_rowid())
}
pub fn rename_preset(db: &Connection, id: i64, name: &str) -> Result<Preset> {
    db.execute(
        "UPDATE presets SET name=? WHERE id=?",
        params![preset_name(name)?, id],
    )
    .context("Please choose a different preset name")?;
    find_preset(db, id)
}
pub fn delete_preset(db: &Connection, id: i64) -> Result<Vec<Preset>> {
    db.execute("DELETE FROM presets WHERE id=?", [id])?;
    list_presets(db)
}

// ---- Imported LUTs ----

const MAX_LUT_FILE: u64 = 64 * 1024 * 1024;
/// The imported table an edit uses. A missing one is an error, never a silent change of look.
pub fn load_custom_lut(c: &Catalog, edit: &Edit) -> Result<Option<Arc<CubeLut>>> {
    let Some(sha) = edit.custom_lut.as_ref().map(|s| s.to_ascii_lowercase()) else {
        return Ok(None);
    };
    if let Some(lut) = c.lut_cache.lock().unwrap().get(&sha) {
        return Ok(Some(Arc::clone(lut)));
    }
    let data: Vec<u8> = c
        .db()?
        .prepare_cached("SELECT data FROM lut_blobs WHERE sha=?")?
        .query_row([&sha], |r| r.get(0))
        .context("The imported LUT for this look is missing. Import it again.")?;
    let lut = Arc::new(CubeLut::from_lut16(&data)?);
    let mut cache = c.lut_cache.lock().unwrap();
    // Renders in progress keep their own reference.
    if cache.len() >= 32 {
        cache.clear();
    }
    cache.insert(sha, Arc::clone(&lut));
    Ok(Some(lut))
}
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let code = (bytes[i] == b'%')
            .then(|| bytes.get(i + 1..i + 3))
            .flatten()
            .filter(|pair| pair.iter().all(u8::is_ascii_hexdigit))
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        out.push(code.unwrap_or(bytes[i]));
        i += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}
/// The bare name of an uploaded file. It never contains a path.
fn upload_name(header: &str) -> String {
    let name = percent_decode(header);
    let name = name.rsplit(['/', '\\', ':']).next().unwrap_or_default();
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let name = name.trim();
    // Keep the end, which holds the extension.
    let extra = name.chars().count().saturating_sub(160);
    name.chars().skip(extra).collect()
}
/// Reads a `.cube` or `.lut16` file, stores its table once and adds it to My looks.
pub fn add_lut(c: &Catalog, filename: &str, bytes: &[u8]) -> Result<Preset> {
    ensure!(!bytes.is_empty(), "The LUT file is empty");
    let binary =
        bytes.starts_with(b"LUT1") || media::ext(Path::new(filename)).as_str() == "lut16";
    let (title, lut) = if binary {
        (None, CubeLut::from_lut16(bytes)?)
    } else {
        CubeLut::parse_cube(&String::from_utf8_lossy(bytes))?
    };
    let data = lut.to_lut16();
    let sha = format!("{:x}", Sha256::digest(&data));
    let stem = Path::new(filename).file_stem().unwrap_or_default();
    let names: Vec<String> = [title.unwrap_or_default(), stem.to_string_lossy().into_owned()]
        .iter()
        // Leave room for a number.
        .map(|s| {
            let clean: String = s.chars().filter(|c| !c.is_control()).take(54).collect();
            clean.trim().to_owned()
        })
        .filter(|s| !s.is_empty())
        .collect();
    let base = names.last().map_or("Imported LUT", String::as_str);
    let mut db = c.db()?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let free = |name: &str| -> Result<bool> {
        Ok(tx
            .prepare_cached("SELECT NOT EXISTS(SELECT 1 FROM presets WHERE name=?)")?
            .query_row([name], |r| r.get(0))?)
    };
    let mut name = None;
    // The title first, then the filename, then a numbered filename.
    for candidate in names
        .iter()
        .cloned()
        .chain((1..10_000).map(|n| match n {
            1 => base.to_owned(),
            n => format!("{base} {n}"),
        }))
    {
        if free(&candidate)? {
            name = Some(candidate);
            break;
        }
    }
    tx.execute(
        "INSERT OR IGNORE INTO lut_blobs(sha,size,data) VALUES(?,?,?)",
        params![sha, u32::from_le_bytes(data[4..8].try_into()?), data],
    )?;
    let recipe = PresetRecipe {
        custom_lut: Some(sha),
        ..Default::default()
    };
    let preset = save_preset(&tx, &name.context("Rename the LUT file")?, recipe)?;
    tx.commit()?;
    Ok(preset)
}
/// Adds every readable file and names the rest.
pub fn add_lut_files(c: &Catalog, paths: Vec<PathBuf>) -> Result<Value> {
    let mut imported = vec![];
    let mut skipped = vec![];
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let added = std::fs::metadata(&path)
            .map_err(anyhow::Error::from)
            .and_then(|md| {
                ensure!(md.len() <= MAX_LUT_FILE, "The LUT file is too large");
                add_lut(c, &name, &std::fs::read(&path)?)
            });
        match added {
            Ok(preset) => imported.push(preset),
            Err(e) => skipped.push(json!({"name":name,"error":format!("{e:#}")})),
        }
    }
    Ok(json!({"customPresets":list_presets(&*c.db()?)?,"imported":imported,"skipped":skipped}))
}
pub fn import_luts(c: &Catalog) -> Result<Value> {
    // Shell dialogs need an STA. Our workers are MTA.
    let picked = std::thread::spawn(|| {
        rfd::FileDialog::new()
            .set_title("Choose LUTs to add to My looks")
            .add_filter("3D LUTs", &["cube", "lut16"])
            .pick_files()
    })
    .join()
    .map_err(|_| anyhow::anyhow!("Could not open the file chooser"))?;
    add_lut_files(c, picked.unwrap_or_default())
}
pub fn upload_lut(c: &Catalog, filename: &str, bytes: &[u8]) -> Result<Value> {
    ensure!(bytes.len() <= 16 * 1024 * 1024, "Use a LUT file up to 16 MB");
    let preset = add_lut(c, &upload_name(filename), bytes)?;
    Ok(json!({"preset":preset,"customPresets":list_presets(&*c.db()?)?}))
}

// Only the open editor holds an unedited, screen-sized working copy. Dragging
// a slider never rereads the file or writes interim changes to the catalog.
pub struct Session {
    token: u64,
    item: Item,
    dimensions: (u32, u32),
    preview: RgbImage,
    small: RgbImage,
    swatch: RgbImage,
    samples: Mutex<Vec<Arc<Sample>>>,
}
/// A photo whose look can be matched. Only its key ever reaches the interface.
struct Sample {
    key: u64,
    path: PathBuf,
    orient: u32,
    name: String,
    // A library photo is matched the way the library shows it.
    edit: Option<Edit>,
    lut: Option<Arc<CubeLut>>,
    // Our own copy of a dropped photo. Any other path belongs to the person using the app.
    temp: bool,
    image: Mutex<Option<Arc<RgbImage>>>,
}
impl Drop for Sample {
    fn drop(&mut self) {
        if self.temp {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}
impl Sample {
    fn new(path: PathBuf, orient: u32) -> Self {
        Self {
            key: NEXT.fetch_add(1, Ordering::Relaxed),
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            path,
            orient,
            edit: None,
            lut: None,
            temp: false,
            image: Mutex::default(),
        }
    }
    fn info(&self) -> Value {
        json!({"key":self.key,"name":self.name})
    }
    // Decode once, then reuse for the thumbnail and every new analysis.
    fn image(&self) -> Result<Arc<RgbImage>> {
        let mut slot = self.image.lock().unwrap();
        if let Some(img) = slot.as_ref() {
            return Ok(Arc::clone(img));
        }
        let limit = self.edit.as_ref().map_or(400, |e| e.decode_limit(400));
        let mut img = media::bitmap(&self.path, self.orient, limit)
            .with_context(|| format!("Could not read {}", self.name))?;
        if let Some(edit) = &self.edit {
            img = edit.apply_with_lut(img, true, self.lut.as_deref());
        }
        let img = Arc::new(img);
        *slot = Some(Arc::clone(&img));
        Ok(img)
    }
}
const MAX_SAMPLES: usize = 16;
fn shrink(img: &RgbImage, side: u32) -> RgbImage {
    let scale = (side as f64 / img.width().max(img.height()) as f64).min(1.);
    let dim = |d: u32| (d as f64 * scale).round().max(1.) as u32;
    if scale < 1. {
        imageops::resize(
            img,
            dim(img.width()),
            dim(img.height()),
            imageops::FilterType::Triangle,
        )
    } else {
        img.clone()
    }
}
static NEXT: AtomicU64 = AtomicU64::new(1);
pub fn begin(c: &Catalog, id: i64, stamp: i64) -> Result<Value> {
    // Track open order via an atomic sequence so a slow decode never overwrites a
    // newer open and we never hold the editor mutex across disk I/O or decode.
    let seq = c.editor_seq.fetch_add(1, Ordering::SeqCst) + 1;
    let (item, presets) = {
        let db = c.db()?;
        (Catalog::item(&db, id)?, list_presets(&db)?)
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
    let small = shrink(&preview, 840);
    let swatch = shrink(&small, 160);
    let token = NEXT.fetch_add(1, Ordering::Relaxed);
    let out = json!({"token":token,"edit":edit,"base":Edit::default(),"auto":enhance(&small),"width":dimensions.0,"height":dimensions.1,
        "builtinLooks":grading::builtin_looks(),"customPresets":presets});
    let mut slot = c.editor.lock().unwrap();
    if c.editor_seq.load(Ordering::SeqCst) == seq {
        *slot = Some(Arc::new(Session {
            token,
            item,
            dimensions,
            preview,
            small,
            swatch,
            samples: Mutex::default(),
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
        &req.edit.render(c, img.clone(), req.quick)?,
        if req.quick { 86 } else { 95 },
    )
}
/// Zero-JPEG-overhead RGBA render for interactive slider frames drawn directly
/// onto `<canvas>` via `putImageData`.
pub fn preview_raw(c: &Catalog, token: u64, req: Preview) -> Result<(u32, u32, Vec<u8>)> {
    let s = session(c, token)?;
    req.edit.validate()?;
    let img = if req.quick { &s.small } else { &s.preview };
    let out = req.edit.render(c, img.clone(), req.quick)?;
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
/// The open photo in one look: `none`, `builtin:<id>` or `custom:<id>`.
pub fn look_thumb(c: &Catalog, token: u64, key: &str) -> Result<Vec<u8>> {
    let s = session(c, token)?;
    let recipe = match key.split_once(':') {
        None if key == "none" => PresetRecipe::default(),
        Some(("builtin", id)) => PresetRecipe {
            look: id.to_owned(),
            ..Default::default()
        },
        Some(("custom", id)) => find_preset(&*c.db()?, id.parse()?)?.recipe,
        _ => bail!("Unknown look"),
    };
    recipe.validate()?;
    let edit = Edit::default().with_color(recipe);
    media::jpeg(&edit.render(c, s.swatch.clone(), true)?, 84)
}
fn check_room(samples: &[Arc<Sample>]) -> Result<()> {
    ensure!(samples.len() < MAX_SAMPLES, "Use up to 16 sample photos");
    Ok(())
}
fn add_sample(samples: &mut Vec<Arc<Sample>>, sample: Sample) -> Result<Value> {
    if let Some(known) = samples.iter().find(|s| s.path == sample.path) {
        return Ok(known.info());
    }
    check_room(samples)?;
    let info = sample.info();
    samples.push(Arc::new(sample));
    Ok(info)
}
/// Registers files chosen in the Windows dialog. Extra files beyond the cap are left out.
pub fn add_files(c: &Catalog, token: u64, paths: Vec<PathBuf>) -> Result<Value> {
    let s = session(c, token)?;
    let mut found = vec![];
    for path in paths {
        if let Ok(md) = std::fs::metadata(&path)
            && md.is_file()
            && media::kind(&path) == Some(false)
        {
            let orient = media::info(&path, &md).orient;
            found.push((path, orient));
        }
    }
    ensure!(!found.is_empty(), "Choose photos in a supported format");
    let mut samples = s.samples.lock().unwrap();
    let mut added = vec![];
    for (path, orient) in found {
        match add_sample(&mut samples, Sample::new(path, orient)) {
            Ok(info) => added.push(info),
            Err(e) if added.is_empty() => return Err(e),
            Err(_) => break,
        }
    }
    Ok(json!(added))
}
pub fn pick_samples(c: &Catalog, token: u64) -> Result<Value> {
    session(c, token)?;
    // Shell dialogs need an STA. Our workers are MTA.
    let picked = std::thread::spawn(|| {
        rfd::FileDialog::new()
            .set_title("Choose photos with a look you like")
            .add_filter(
                "Photos",
                &[
                    "jpg", "jpeg", "png", "webp", "heic", "heif", "bmp", "tif", "tiff",
                ],
            )
            .pick_files()
    })
    .join()
    .map_err(|_| anyhow::anyhow!("Could not open the photo chooser"))?;
    match picked {
        Some(paths) => add_files(c, token, paths),
        None => Ok(json!([])),
    }
}
pub fn add_library_sample(c: &Catalog, token: u64, id: i64) -> Result<Value> {
    let s = session(c, token)?;
    let item = {
        let db = c.db()?;
        Catalog::item(&db, id)?
    };
    ensure!(
        media::kind(&item.path) == Some(false),
        "Choose a still photo"
    );
    item.verify()?;
    let edit = item.edit.as_deref().map(Edit::parse).transpose()?;
    let mut sample = Sample::new(item.path, item.orient);
    if let Some(edit) = &edit {
        sample.lut = load_custom_lut(c, edit)?;
    }
    sample.edit = edit;
    add_sample(&mut s.samples.lock().unwrap(), sample)
}
fn image_type(bytes: &[u8]) -> Option<&'static str> {
    let at = |i: usize, magic: &[u8]| bytes.get(i..).is_some_and(|b| b.starts_with(magic));
    match () {
        _ if at(0, b"\xff\xd8\xff") => Some("jpg"),
        _ if at(0, b"\x89PNG\r\n\x1a\n") => Some("png"),
        _ if at(0, b"RIFF") && at(8, b"WEBP") => Some("webp"),
        _ if at(0, b"BM") => Some("bmp"),
        _ if at(0, b"II*\0") || at(0, b"MM\0*") => Some("tif"),
        _ if at(4, b"ftyp")
            && [b"heic", b"heix", b"hevc", b"heim", b"heis", b"mif1", b"msf1"]
                .iter()
                .any(|brand| at(8, *brand)) =>
        {
            Some("heic")
        }
        _ => None,
    }
}
/// Registers a photo dropped from File Explorer. The interface only ever sees its bytes,
/// so the session keeps a temporary copy until the sample is removed or editing ends.
pub fn upload_sample(c: &Catalog, token: u64, filename: &str, bytes: &[u8]) -> Result<Value> {
    let s = session(c, token)?;
    ensure!(!bytes.is_empty(), "The photo is empty");
    ensure!(bytes.len() <= 64 * 1024 * 1024, "Use sample photos up to 64 MB");
    check_room(&s.samples.lock().unwrap())?;
    let name = upload_name(filename);
    let ext = if media::kind(Path::new(&name)) == Some(false) {
        media::ext(Path::new(&name))
    } else {
        image_type(bytes)
            .context("Choose photos in a supported format")?
            .to_owned()
    };
    let folder = std::env::temp_dir().join("family-photos-samples");
    std::fs::create_dir_all(&folder)?;
    let started = std::time::SystemTime::now()
        .duration_since(std::time::SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let path = folder.join(format!(
        "{}-{started}-{}.{ext}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    // From here on, every early return removes the copy.
    let mut sample = Sample::new(path, 1);
    sample.temp = true;
    sample.name = if name.is_empty() {
        "Dropped photo".into()
    } else {
        name
    };
    std::fs::write(&sample.path, bytes)?;
    sample.orient = media::info(&sample.path, &std::fs::metadata(&sample.path)?).orient;
    media::bitmap(&sample.path, sample.orient, 240)
        .with_context(|| format!("Could not read {}", sample.name))?;
    add_sample(&mut s.samples.lock().unwrap(), sample)
}
pub fn remove_sample(c: &Catalog, token: u64, key: u64) -> Result<Value> {
    let s = session(c, token)?;
    let mut samples = s.samples.lock().unwrap();
    samples.retain(|x| x.key != key);
    Ok(samples.iter().map(|x| x.info()).collect())
}
pub fn clear_samples(c: &Catalog, token: u64) -> Result<()> {
    session(c, token)?.samples.lock().unwrap().clear();
    Ok(())
}
fn sample(s: &Session, key: u64) -> Result<Arc<Sample>> {
    let samples = s.samples.lock().unwrap();
    samples
        .iter()
        .find(|x| x.key == key)
        .cloned()
        .context("Choose the sample photo again")
}
pub fn sample_thumb(c: &Catalog, token: u64, key: u64) -> Result<Vec<u8>> {
    let s = session(c, token)?;
    media::jpeg(&shrink(&*sample(&s, key)?.image()?, 240), 84)
}
pub fn match_samples(c: &Catalog, token: u64, mut keys: Vec<u64>) -> Result<Value> {
    let s = session(c, token)?;
    keys.sort_unstable();
    keys.dedup();
    ensure!(!keys.is_empty(), "Choose at least one sample photo");
    let chosen = keys
        .into_iter()
        .map(|key| sample(&s, key))
        .collect::<Result<Vec<_>>>()?;
    let decoded: Vec<_> = std::thread::scope(|scope| {
        let jobs: Vec<_> = chosen
            .chunks(chosen.len().div_ceil(4))
            .map(|part| {
                scope.spawn(move || {
                    media::com_init();
                    part.iter().map(|x| x.image()).collect::<Vec<_>>()
                })
            })
            .collect();
        jobs.into_iter()
            .flat_map(|job| job.join().unwrap_or_default())
            .collect()
    });
    let mut images = vec![];
    let mut names = vec![];
    let mut skipped = vec![];
    for (x, result) in chosen.iter().zip(decoded) {
        match result {
            Ok(img) => {
                images.push((*img).clone());
                names.push(&x.name);
            }
            Err(_) => skipped.push(&x.name),
        }
    }
    ensure!(
        !images.is_empty(),
        "None of the sample photos could be read. Try different photos."
    );
    let label = match names[..] {
        [name] => format!("Matched to {name}"),
        _ => format!("Matched to {} photos", names.len()),
    };
    let look = grading::analyze_samples(&images, label)?;
    Ok(json!({"match_look":look,"skipped":skipped}))
}
pub fn save(c: &Catalog, token: u64, mut edit: Edit) -> Result<Value> {
    edit.validate()?;
    edit.normalize();
    let s = session(c, token)?;
    let lut = load_custom_lut(c, &edit)?;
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
        let adjusted = edit.apply_with_lut(s.preview.clone(), false, lut.as_deref());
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
