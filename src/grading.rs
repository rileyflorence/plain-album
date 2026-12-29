//! Film looks, color balance and look matching. Color work happens in Oklab and is
//! baked into one small 3D table, so a render costs the same however many stages are on.
use anyhow::{Context, Result, bail, ensure};
use image::{RgbImage, imageops};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    f32::consts::{PI, TAU},
    sync::OnceLock,
};

type Rgb = [f32; 3];
type Lab = [f32; 3];

// ---- Color spaces ----

fn to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}
fn to_srgb(v: f32) -> f32 {
    let v = v.clamp(0., 1.);
    if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1. / 2.4) - 0.055
    }
}
fn lab_from_linear([r, g, b]: Rgb) -> Lab {
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}
fn linear_from_lab([l, a, b]: Lab) -> Rgb {
    let x = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let y = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let z = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * x - 3.307_711_6 * y + 0.230_969_94 * z,
        -1.268_438 * x + 2.609_757_4 * y - 0.341_319_4 * z,
        -0.004_196_086_3 * x - 0.703_418_6 * y + 1.707_614_7 * z,
    ]
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn smoothstep(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Chroma as a fraction of what sRGB can show at this lightness and hue.
// Exact from KNEE upward. Anything smaller is comfortably in gamut and reads as 0.
const KNEE: f32 = 0.85;
fn gamut_ratio([l, a, b]: Lab) -> f32 {
    let inside = |t: f32| {
        linear_from_lab([l, a * t, b * t])
            .iter()
            .all(|v| (-0.0002..=1.0002).contains(v))
    };
    let (mut low, mut high) = (0., 1. / KNEE);
    if inside(high) {
        return 0.;
    }
    for _ in 0..13 {
        let mid = (low + high) * 0.5;
        if inside(mid) {
            low = mid
        } else {
            high = mid
        }
    }
    1. / low.max(0.0001)
}
/// Convert to sRGB, easing chroma toward neutral at the edge of the gamut. Colors
/// that were already near the edge in `from` stay as vivid as they started.
fn soft_clip([l, a, b]: Lab, from: Lab) -> Rgb {
    let l = l.clamp(0., 1.);
    if a.hypot(b) < 0.00001 {
        return [to_srgb(l * l * l); 3];
    }
    let ratio = gamut_ratio([l, a, b]);
    let mut keep = 1.;
    if ratio > KNEE {
        let knee = gamut_ratio(from).clamp(KNEE, 1.);
        if ratio > knee {
            let room = 1. - knee;
            let eased = if room > 0.001 {
                knee + room * (1. - (-(ratio - knee) / room).exp())
            } else {
                1.
            };
            keep = eased / ratio;
        }
    }
    linear_from_lab([l, a * keep, b * keep]).map(to_srgb)
}

/// Monotone cubic through N points. Harmonic tangents never overshoot.
struct Curve<const N: usize> {
    x: [f32; N],
    y: [f32; N],
    slope: [f32; N],
}
impl<const N: usize> Curve<N> {
    fn new(x: [f32; N], y: [f32; N]) -> Self {
        let step = |i: usize| (y[i + 1] - y[i]) / (x[i + 1] - x[i]);
        let mut slope = [0.; N];
        slope[0] = step(0);
        slope[N - 1] = step(N - 2);
        for (i, s) in slope.iter_mut().enumerate().take(N - 1).skip(1) {
            let (a, b) = (step(i - 1), step(i));
            if a * b > 0. {
                *s = 2. * a * b / (a + b);
            }
        }
        Self { x, y, slope }
    }
    fn at(&self, v: f32) -> f32 {
        let v = v.clamp(self.x[0], self.x[N - 1]);
        let i = (1..N - 1).find(|&i| v < self.x[i]).unwrap_or(N - 1) - 1;
        let dx = self.x[i + 1] - self.x[i];
        let t = (v - self.x[i]) / dx;
        let u = 1. - t;
        self.y[i] * (1. + 2. * t) * u * u
            + self.slope[i] * dx * t * u * u
            + self.y[i + 1] * t * t * (3. - 2. * t)
            - self.slope[i + 1] * dx * t * t * u
    }
}

// ---- Recipes ----

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ColorWheel {
    pub hue: i16, // Oklch degrees
    pub sat: i16,
    pub lum: i16,
}
impl ColorWheel {
    fn valid(&self) -> bool {
        (0..=360).contains(&self.hue)
            && (0..=100).contains(&self.sat)
            && (-100..=100).contains(&self.lum)
    }
    fn active(&self) -> bool {
        self.sat != 0 || self.lum != 0
    }
    fn normalize(&mut self) {
        self.hue = if self.sat == 0 { 0 } else { self.hue % 360 };
    }
    fn cast(&self) -> [f32; 2] {
        let (sin, cos) = (self.hue as f32).to_radians().sin_cos();
        let chroma = self.sat as f32 * 0.0015;
        [cos * chroma, sin * chroma]
    }
}

/// The color and tone of one or more sample photos, small enough to live in a recipe.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MatchLook {
    pub version: u8,
    pub label: String,
    pub summary: String,
    // Shadow, midtone, highlight and accent.
    pub swatches: [String; 4],
    pub l_curve: [f32; 9],
    pub zone_a: [f32; 5],
    pub zone_b: [f32; 5],
    pub global_sat: f32,
    pub hue_sat: [f32; 12],
    pub hue_shift: [f32; 12],
    pub hue_lum: [f32; 12],
    pub mono: f32,
}
// Input lightness for each point of a matched curve.
const ANCHORS: [f32; 9] = [0.01, 0.06, 0.16, 0.30, 0.48, 0.66, 0.80, 0.91, 0.99];

impl MatchLook {
    pub fn validate(&self) -> Result<()> {
        // NaN and infinity fail every range check.
        let within = |values: &[f32], low: f32, high: f32| {
            values.iter().all(|v| (low..=high).contains(v))
        };
        let hex = |s: &String| {
            s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
        };
        ensure!(self.version == 1, "Unsupported matched look");
        ensure!(
            self.label.chars().count() <= 80
                && self.summary.chars().count() <= 200
                && self.swatches.iter().all(hex)
                && within(&self.l_curve, 0., 1.)
                && self.l_curve.is_sorted()
                && within(&self.zone_a, -0.18, 0.18)
                && within(&self.zone_b, -0.18, 0.18)
                && within(&[self.global_sat], 0., 2.)
                && within(&self.hue_sat, 0., 2.)
                && within(&self.hue_shift, -0.5, 0.5)
                && within(&self.hue_lum, -0.15, 0.15)
                && within(&[self.mono], 0., 1.),
            "Invalid matched look"
        );
        Ok(())
    }
}

/// Every color and tone setting of an edit. Presets never carry crop or rotation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PresetRecipe {
    pub exposure: i16,
    pub contrast: i16,
    pub highlights: i16,
    pub shadows: i16,
    pub warmth: i16,
    pub tint: i16,
    pub saturation: i16,
    pub vibrance: i16,
    pub sharpness: i16,
    pub mono: bool,
    pub fade: i16,
    pub grain: i16,
    pub grade_shadows: ColorWheel,
    pub grade_midtones: ColorWheel,
    pub grade_highlights: ColorWheel,
    pub look: String,
    pub look_strength: i16,
    pub match_look: Option<MatchLook>,
    pub match_tone: i16,
    // SHA-256 of an imported table in the catalog's `lut_blobs`.
    pub custom_lut: Option<String>,
}
impl Default for PresetRecipe {
    fn default() -> Self {
        Self {
            exposure: 0,
            contrast: 0,
            highlights: 0,
            shadows: 0,
            warmth: 0,
            tint: 0,
            saturation: 0,
            vibrance: 0,
            sharpness: 0,
            mono: false,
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
impl PresetRecipe {
    fn wheels(&self) -> [ColorWheel; 3] {
        [self.grade_shadows, self.grade_midtones, self.grade_highlights]
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            (-200..=200).contains(&self.exposure)
                && [
                    self.contrast,
                    self.highlights,
                    self.shadows,
                    self.warmth,
                    self.tint,
                    self.saturation,
                    self.vibrance
                ]
                .iter()
                .all(|x| (-100..=100).contains(x))
                && [
                    self.sharpness,
                    self.fade,
                    self.grain,
                    self.look_strength,
                    self.match_tone
                ]
                .iter()
                .all(|x| (0..=100).contains(x))
                && self.wheels().iter().all(ColorWheel::valid),
            "Invalid adjustment"
        );
        ensure!(
            self.look.is_empty() || film(&self.look).is_some() || stock(&self.look).is_some(),
            "Unknown look"
        );
        if let Some(look) = &self.match_look {
            ensure!(self.look.is_empty(), "Choose either a preset or a matched look");
            look.validate()?;
        }
        if let Some(sha) = &self.custom_lut {
            ensure!(
                self.look.is_empty() && self.match_look.is_none(),
                "Choose either an imported LUT or another look"
            );
            ensure!(
                (20..=64).contains(&sha.len()) && sha.bytes().all(|b| b.is_ascii_hexdigit()),
                "Invalid imported LUT"
            );
        }
        Ok(())
    }
    /// Settings that make no visible difference return to their defaults.
    pub fn normalize(&mut self) {
        self.grade_shadows.normalize();
        self.grade_midtones.normalize();
        self.grade_highlights.normalize();
        if let Some(sha) = &mut self.custom_lut {
            sha.make_ascii_lowercase();
        }
        if self.look.is_empty() && self.match_look.is_none() && self.custom_lut.is_none() {
            self.look_strength = 100;
        }
        if self.match_look.is_none() {
            self.match_tone = 100;
        }
    }
    fn look_active(&self) -> bool {
        self.look_strength > 0
            && (!self.look.is_empty() || self.match_look.is_some() || self.custom_lut.is_some())
    }
    /// Whether a stage beyond the basic sliders changes color. Grain runs separately.
    pub fn grades_color(&self) -> bool {
        self.tint != 0
            || self.fade != 0
            || self.look_active()
            || self.wheels().iter().any(ColorWheel::active)
    }
}

// ---- Built-in looks ----

struct Film {
    id: &'static str,
    name: &'static str,
    category: &'static str,
    subtitle: &'static str,
    grain: i16,
    // Linear RGB sensitivity of a black and white stock.
    mono: Option<Rgb>,
    // Output lightness at FILM_ANCHORS: toe, midtones and shoulder.
    curve: [f32; 7],
    // Oklab a (green to magenta) and b (blue to yellow) casts.
    shadow: [f32; 2],
    midtone: [f32; 2],
    highlight: [f32; 2],
    sat: f32,
    // Dye response every 30 degrees of Oklch hue: pink, red, orange (skin), gold,
    // lime (foliage), green, teal, cyan, sky, blue, violet, magenta.
    hue_sat: [f32; 12],
    hue_shift: [f32; 12], // degrees
    hue_lum: [f32; 12],
}
const FILM_ANCHORS: [f32; 7] = [0., 0.15, 0.30, 0.50, 0.70, 0.85, 1.];
const PLAIN: Film = Film {
    id: "",
    name: "",
    category: "film",
    subtitle: "",
    grain: 0,
    mono: None,
    curve: FILM_ANCHORS,
    shadow: [0.; 2],
    midtone: [0.; 2],
    highlight: [0.; 2],
    sat: 1.,
    hue_sat: [1.; 12],
    hue_shift: [0.; 12],
    hue_lum: [0.; 12],
};
static FILMS: [Film; 18] = [
    Film {
        id: "portra_400",
        name: "Portra 400",
        subtitle: "Warm natural skin, soft highlights and pastel greens",
        grain: 14,
        curve: [0.04, 0.17, 0.318, 0.528, 0.725, 0.86, 0.985],
        shadow: [-0.002, 0.004],
        midtone: [0.006, 0.014],
        highlight: [0.005, 0.017],
        sat: 0.95,
        hue_sat: [0.95, 0.94, 1.04, 0.98, 0.82, 0.76, 0.80, 0.86, 0.88, 0.88, 0.90, 0.92],
        hue_shift: [4., 6., 1., -3., -4., 4., 4., 0., -4., -5., 0., 3.],
        hue_lum: [0.01, 0.012, 0.016, 0.01, 0.014, 0.016, 0.01, 0.01, 0.008, 0.01, 0., 0.],
        ..PLAIN
    },
    Film {
        id: "portra_160",
        name: "Portra 160",
        subtitle: "Airy contrast, luminous skin and creamy highlights",
        grain: 8,
        curve: [0.045, 0.182, 0.338, 0.555, 0.748, 0.876, 0.99],
        shadow: [0.001, 0.],
        midtone: [0.005, 0.008],
        highlight: [0.005, 0.013],
        sat: 0.87,
        hue_sat: [0.94, 0.92, 1.03, 0.94, 0.82, 0.78, 0.82, 0.88, 0.92, 0.92, 0.92, 0.94],
        hue_shift: [3., 5., 1., -2., -2., 5., 4., 0., -3., -4., 0., 2.],
        hue_lum: [0.014, 0.016, 0.02, 0.012, 0.014, 0.016, 0.012, 0.012, 0.012, 0.014, 0., 0.],
        ..PLAIN
    },
    Film {
        id: "gold_200",
        name: "Kodak Gold 200",
        subtitle: "Sunny warmth, golden yellows and lively reds",
        grain: 18,
        curve: [0.03, 0.155, 0.305, 0.526, 0.73, 0.868, 0.985],
        shadow: [0.005, 0.009],
        midtone: [0.009, 0.029],
        highlight: [0.005, 0.034],
        sat: 1.06,
        hue_sat: [1.02, 1.10, 1.08, 1.14, 0.98, 0.86, 0.82, 0.82, 0.84, 0.86, 0.90, 0.98],
        hue_shift: [6., 6., 3., -5., -9., -7., 0., 0., -5., -6., 0., 5.],
        hue_lum: [0., 0., 0.01, 0.016, 0.006, -0.004, 0., 0., 0., 0., 0., 0.],
        ..PLAIN
    },
    Film {
        id: "ektar_100",
        name: "Ektar 100",
        subtitle: "Crisp contrast with punchy reds and cobalt blues",
        grain: 8,
        curve: [0., 0.115, 0.27, 0.497, 0.725, 0.882, 1.],
        shadow: [0., -0.006],
        midtone: [0.002, 0.001],
        highlight: [0.002, 0.006],
        sat: 1.16,
        hue_sat: [1.10, 1.20, 1.06, 1.06, 1.02, 1.04, 1.06, 1.08, 1.14, 1.20, 1.06, 1.06],
        hue_shift: [2., -2., -2., -2., 3., 4., 4., 6., 6., 3., 0., 0.],
        hue_lum: [
            -0.008, -0.018, 0., 0.004, -0.008, -0.014, -0.012, -0.014, -0.022, -0.026, -0.014,
            -0.008,
        ],
        ..PLAIN
    },
    Film {
        id: "classic_chrome",
        name: "Classic Chrome",
        subtitle: "Muted blues, olive greens and documentary depth",
        grain: 12,
        curve: [0.015, 0.124, 0.268, 0.47, 0.676, 0.836, 0.975],
        shadow: [-0.004, -0.004],
        midtone: [-0.001, 0.005],
        highlight: [0.001, 0.008],
        sat: 0.80,
        hue_sat: [0.92, 1.12, 1.02, 0.94, 0.86, 0.76, 0.76, 0.78, 0.76, 0.76, 0.80, 0.84],
        hue_shift: [2., 3., -1., -3., -10., -12., 0., 2., -8., -11., -4., 2.],
        hue_lum: [
            0., -0.008, 0., -0.004, -0.014, -0.018, -0.012, -0.012, -0.02, -0.02, -0.01, 0.,
        ],
        ..PLAIN
    },
    Film {
        id: "superia_400",
        name: "Superia 400",
        subtitle: "Everyday 35mm with emerald shadows and rosy skin",
        grain: 20,
        curve: [0.025, 0.138, 0.288, 0.507, 0.722, 0.87, 0.99],
        shadow: [-0.016, 0.001],
        midtone: [0.002, 0.004],
        highlight: [0.009, 0.007],
        sat: 1.04,
        hue_sat: [1.06, 1.06, 1.02, 0.98, 1.02, 1.08, 1.06, 1., 0.98, 0.98, 1., 1.06],
        hue_shift: [-2., -4., -3., 2., 6., 9., 4., 0., -4., -4., 0., 0.],
        hue_lum: [0., 0., 0.006, 0., -0.004, -0.008, -0.006, 0., 0., -0.004, 0., 0.],
        ..PLAIN
    },
    Film {
        id: "velvia_50",
        name: "Velvia 50",
        subtitle: "Rich slide film with vivid greens and radiant gold",
        grain: 6,
        curve: [0., 0.098, 0.25, 0.482, 0.717, 0.884, 1.],
        shadow: [0.003, -0.007],
        midtone: [0.004, 0.003],
        highlight: [0.006, 0.010],
        sat: 1.34,
        hue_sat: [1.10, 1.08, 0.98, 1.10, 1.18, 1.20, 1.14, 1.08, 1.10, 1.12, 1.12, 1.16],
        hue_shift: [-2., -2., 0., -2., 6., 5., 0., 2., 5., 4., 2., 0.],
        hue_lum: [
            -0.01, -0.016, 0., 0.004, -0.012, -0.02, -0.016, -0.014, -0.022, -0.026, -0.016, -0.01,
        ],
        ..PLAIN
    },
    Film {
        id: "cinestill_800t",
        name: "CineStill 800T",
        subtitle: "Cinematic teal shadows and glowing amber highlights",
        grain: 22,
        curve: [0.02, 0.127, 0.272, 0.492, 0.712, 0.874, 0.995],
        shadow: [-0.024, -0.024],
        midtone: [-0.006, -0.004],
        highlight: [0.014, 0.034],
        sat: 1.0,
        hue_sat: [1., 1.10, 1.12, 1.04, 0.84, 0.82, 1.04, 1.10, 1.02, 0.94, 0.88, 0.92],
        hue_shift: [6., 7., 2., -5., -4., 14., 9., 0., -10., -13., -6., 4.],
        hue_lum: [0., 0.004, 0.01, 0.006, -0.006, -0.01, -0.006, 0., -0.006, -0.01, -0.006, 0.],
        ..PLAIN
    },
    Film {
        id: "tri_x_400",
        name: "Tri-X 400",
        subtitle: "Bold photojournalism with deep blacks and bright skin",
        grain: 28,
        mono: Some([0.52, 0.41, 0.07]),
        curve: [0., 0.092, 0.24, 0.482, 0.735, 0.902, 1.],
        ..PLAIN
    },
    Film {
        id: "ilford_hp5",
        name: "Ilford HP5",
        subtitle: "Creamy silver midtones and open matte shadows",
        grain: 22,
        mono: Some([0.31, 0.58, 0.11]),
        curve: [0.062, 0.188, 0.328, 0.522, 0.712, 0.85, 0.975],
        ..PLAIN
    },
    Film {
        id: "soft_portrait",
        name: "Soft Portrait",
        category: "everyday",
        subtitle: "Flattering warm skin with a gentle glow",
        curve: [0.018, 0.175, 0.336, 0.546, 0.736, 0.866, 0.985],
        shadow: [0.003, 0.004],
        midtone: [0.007, 0.010],
        highlight: [0.004, 0.010],
        sat: 0.95,
        hue_sat: [0.94, 0.90, 1., 0.98, 0.90, 0.88, 0.90, 0.94, 0.96, 0.96, 0.94, 0.94],
        hue_shift: [3., 5., 0., -2., 0., 0., 0., 0., 0., 0., 0., 2.],
        hue_lum: [0.012, 0.016, 0.02, 0.01, 0.004, 0.004, 0.004, 0.004, 0.004, 0.004, 0., 0.006],
        ..PLAIN
    },
    Film {
        id: "golden_hour",
        name: "Golden Hour",
        category: "everyday",
        subtitle: "Honeyed sunlight and glowing highlights",
        curve: [0.015, 0.15, 0.306, 0.526, 0.736, 0.88, 0.995],
        shadow: [0.009, 0.010],
        midtone: [0.014, 0.036],
        highlight: [0.010, 0.046],
        sat: 1.05,
        hue_sat: [1.02, 1.06, 1.08, 1.12, 1., 0.88, 0.82, 0.80, 0.78, 0.80, 0.86, 0.96],
        hue_shift: [7., 7., 4., -5., -10., -8., 0., 0., 0., 0., 0., 6.],
        hue_lum: [0.004, 0.004, 0.012, 0.016, 0.008, 0., 0., 0., 0., 0., 0., 0.],
        ..PLAIN
    },
    Film {
        id: "bright_airy",
        name: "Bright & Airy",
        category: "everyday",
        subtitle: "Lifted light and clean soft pastels",
        curve: [0.04, 0.205, 0.378, 0.596, 0.786, 0.905, 1.],
        shadow: [0.002, -0.002],
        midtone: [0.003, 0.003],
        highlight: [0.002, 0.005],
        sat: 0.88,
        hue_sat: [0.96, 0.94, 1., 0.92, 0.82, 0.82, 0.88, 0.94, 0.96, 0.94, 0.92, 0.94],
        hue_shift: [2., 4., 0., -2., 2., 4., 2., 0., -3., -3., 0., 0.],
        hue_lum: [0.01, 0.012, 0.014, 0.01, 0.018, 0.02, 0.016, 0.014, 0.014, 0.014, 0.01, 0.01],
        ..PLAIN
    },
    Film {
        id: "crisp_daylight",
        name: "Crisp Daylight",
        category: "everyday",
        subtitle: "Clean whites, clear contrast and natural color",
        curve: [0., 0.127, 0.284, 0.508, 0.727, 0.882, 1.],
        shadow: [0., -0.003],
        midtone: [0., -0.001],
        sat: 1.10,
        hue_sat: [1., 1., 0.97, 1.02, 1.06, 1.05, 1.04, 1.05, 1.08, 1.07, 1.02, 1.],
        hue_lum: [0., 0., 0.004, 0.004, 0., -0.002, 0., 0., -0.006, -0.006, 0., 0.],
        ..PLAIN
    },
    Film {
        id: "warm_nostalgia",
        name: "Warm Nostalgia",
        category: "everyday",
        subtitle: "Matte blacks and cozy vintage midtones",
        grain: 10,
        curve: [0.115, 0.218, 0.346, 0.526, 0.702, 0.838, 0.955],
        shadow: [0.010, 0.012],
        midtone: [0.010, 0.026],
        highlight: [0.004, 0.030],
        sat: 0.84,
        hue_sat: [0.96, 1., 1.04, 1.02, 0.86, 0.80, 0.78, 0.76, 0.72, 0.72, 0.80, 0.92],
        hue_shift: [5., 5., 2., -4., -10., -8., 0., -3., -10., -12., -4., 4.],
        hue_lum: [0., 0., 0.008, 0.006, 0., 0., 0., 0., 0., 0., 0., 0.],
        ..PLAIN
    },
    Film {
        id: "moody_cozy",
        name: "Moody Cozy",
        category: "everyday",
        subtitle: "Deep shadows and warm amber interiors",
        grain: 8,
        curve: [0.02, 0.12, 0.256, 0.448, 0.654, 0.826, 0.98],
        shadow: [0.002, 0.003],
        midtone: [0.010, 0.021],
        highlight: [0.008, 0.027],
        sat: 0.90,
        hue_sat: [0.98, 1.06, 1.10, 1.02, 0.76, 0.66, 0.66, 0.68, 0.70, 0.70, 0.80, 0.92],
        hue_shift: [5., 5., 2., -5., -10., -4., 0., 0., -4., -4., 0., 4.],
        hue_lum: [
            0., 0., 0.008, 0., -0.014, -0.018, -0.014, -0.012, -0.012, -0.012, -0.006, 0.,
        ],
        ..PLAIN
    },
    Film {
        id: "coastal_breeze",
        name: "Coastal Breeze",
        category: "everyday",
        subtitle: "Fresh light, aqua blues and warm sand",
        curve: [0.01, 0.156, 0.322, 0.543, 0.75, 0.892, 1.],
        shadow: [-0.007, -0.010],
        midtone: [-0.004, -0.002],
        highlight: [0.001, 0.007],
        sat: 1.04,
        hue_sat: [0.96, 0.96, 1.02, 1., 0.92, 0.94, 1.10, 1.18, 1.16, 1.08, 0.94, 0.94],
        hue_shift: [2., 3., 1., -2., 3., 8., 5., 0., -13., -15., -6., 0.],
        hue_lum: [0., 0.004, 0.01, 0.008, 0.008, 0.01, 0.018, 0.02, 0.018, 0.014, 0., 0.],
        ..PLAIN
    },
    Film {
        id: "timeless_sepia",
        name: "Timeless Sepia",
        category: "everyday",
        subtitle: "Refined silver-brown monochrome",
        grain: 10,
        mono: Some([0.34, 0.56, 0.10]),
        curve: [0.05, 0.168, 0.31, 0.507, 0.706, 0.852, 0.98],
        shadow: [0.011, 0.020],
        midtone: [0.013, 0.034],
        highlight: [0.006, 0.025],
        ..PLAIN
    },
];
fn film(id: &str) -> Option<&'static Film> {
    FILMS.iter().find(|f| f.id == id)
}
pub fn builtin_looks() -> Value {
    let films = FILMS.iter().map(|f| {
        json!({"id":f.id,"name":f.name,"category":f.category,"subtitle":f.subtitle,
            "default_grain":f.grain,"mono":f.mono.is_some()})
    });
    let stocks = STOCKS.iter().map(|s| {
        json!({"id":s.id,"name":s.name,"category":"lut","subtitle":s.subtitle,
            "default_grain":s.grain,"mono":s.mono})
    });
    films.chain(stocks).collect()
}

// ---- 3D LUTs ----

/// The cell and fraction along one axis of a table with `n` points, for `v` from 0 to 1.
fn axis(v: f32, n: usize) -> (usize, f32) {
    let x = v.clamp(0., 1.) * (n - 1) as f32;
    let cell = (x as usize).min(n - 2);
    (cell, x - cell as f32)
}
/// Tetrahedral interpolation keeps the gray axis exactly neutral. Red varies fastest.
#[inline(always)]
fn tetrahedral(nodes: &[[f32; 4]], n: usize, axes: [(usize, f32); 3]) -> Rgb {
    let [(ri, r), (gi, g), (bi, b)] = axes;
    let (red, green, blue) = (1, n, n * n);
    // Walk the cell from corner to corner along the largest fraction first.
    let (first, second, x, y, z) = if r >= g {
        if g >= b {
            (red, red + green, r, g, b)
        } else if r >= b {
            (red, red + blue, r, b, g)
        } else {
            (blue, red + blue, b, r, g)
        }
    } else if b >= g {
        (blue, green + blue, b, g, r)
    } else if b >= r {
        (green, green + blue, g, b, r)
    } else {
        (green, red + green, g, r, b)
    };
    let i = ri + gi * green + bi * blue;
    let c0 = &nodes[i];
    let c1 = &nodes[i + first];
    let c2 = &nodes[i + second];
    let c3 = &nodes[i + red + green + blue];
    std::array::from_fn(|k| c0[k] * (1. - x) + c1[k] * (x - y) + c2[k] * (y - z) + c3[k] * z)
}

/// A finished look as a table, sRGB in and sRGB out.
pub struct CubeLut {
    size: usize,
    // Red varies fastest. Values are 0 to 1. The fourth lane is padding.
    nodes: Vec<[f32; 4]>,
}
/// Imported tables are stored at this size, about 215 KB each.
const STORED: usize = 33;
impl CubeLut {
    /// "LUT1", a little-endian u32 size, then 16-bit little-endian RGB.
    pub fn from_lut16(bytes: &[u8]) -> Result<Self> {
        ensure!(bytes.len() >= 8 && bytes.starts_with(b"LUT1"), "Not a .lut16 file");
        let size = u32::from_le_bytes(bytes[4..8].try_into()?) as usize;
        ensure!((2..=65).contains(&size), "Unsupported LUT size");
        ensure!(
            bytes.len() == 8 + size.pow(3) * 6,
            "The LUT file is incomplete or damaged"
        );
        let nodes = bytes[8..]
            .chunks_exact(6)
            .map(|p| {
                let v = |i: usize| u16::from_le_bytes([p[i], p[i + 1]]) as f32 / 65535.;
                [v(0), v(2), v(4), 0.]
            })
            .collect();
        Ok(Self { size, nodes })
    }
    pub fn to_lut16(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(8 + self.nodes.len() * 6);
        out.extend(b"LUT1");
        out.extend((self.size as u32).to_le_bytes());
        for v in self.nodes.iter().flat_map(|node| &node[..3]) {
            out.extend(((v * 65535.).round() as u16).to_le_bytes());
        }
        out
    }
    /// Reads an Adobe/Iridas 3D `.cube` file and its title. The domain describes the
    /// input range, so other ranges are resampled to cover 0 to 1.
    pub fn parse_cube(text: &str) -> Result<(Option<String>, Self)> {
        const MAX: usize = 129;
        let mut title = None;
        let (mut size, mut shaper) = (None, false);
        let (mut low, mut high) = ([0f32; 3], [1f32; 3]);
        let mut nodes = vec![];
        for (n, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            let numbers = |text: &str| -> Result<Vec<f32>> {
                text.split_whitespace()
                    .map(|v| v.parse().ok().filter(|v: &f32| v.is_finite()))
                    .collect::<Option<_>>()
                    .with_context(|| format!("Unreadable number on line {}", n + 1))
            };
            let triple = |text: &str| -> Result<Rgb> {
                numbers(text)?
                    .try_into()
                    .ok()
                    .with_context(|| format!("Expected three numbers on line {}", n + 1))
            };
            match key {
                "TITLE" => {
                    let name = rest.trim().trim_matches('"').trim();
                    title = (!name.is_empty()).then(|| name.to_owned());
                }
                "LUT_3D_SIZE" => {
                    let points: usize = rest.trim().parse().context("Unreadable LUT size")?;
                    ensure!((2..=MAX).contains(&points), "Unsupported LUT size");
                    size = Some(points);
                }
                "LUT_1D_SIZE" => shaper = true,
                "DOMAIN_MIN" => low = triple(rest)?,
                "DOMAIN_MAX" => high = triple(rest)?,
                "LUT_3D_INPUT_RANGE" => {
                    let range = numbers(rest)?;
                    ensure!(range.len() == 2, "Expected two numbers on line {}", n + 1);
                    (low, high) = ([range[0]; 3], [range[1]; 3]);
                }
                // Other programs add their own keywords. "nan" and "inf" are bad numbers.
                _ if key.parse::<f32>().is_err()
                    && key.starts_with(|c: char| c.is_ascii_alphabetic()) => {}
                _ => {
                    let [r, g, b] = triple(line)?.map(|v| v.clamp(0., 1.));
                    ensure!(nodes.len() < MAX.pow(3), "The LUT has too many colors");
                    nodes.push([r, g, b, 0.]);
                }
            }
        }
        let size = match size {
            Some(size) => size,
            None if shaper => bail!("This is a 1D LUT. Choose a 3D .cube file."),
            None => bail!("This is not a 3D .cube file"),
        };
        ensure!(
            !shaper,
            "This LUT combines 1D and 3D tables. Export it as a plain 3D .cube file."
        );
        ensure!(
            low.iter().zip(&high).all(|(low, high)| low < high),
            "Invalid LUT domain"
        );
        ensure!(
            nodes.len() == size.pow(3),
            "Expected {} colors in the LUT, found {}",
            size.pow(3),
            nodes.len()
        );
        let mut lut = Self { size, nodes };
        if size > STORED || low != [0.; 3] || high != [1.; 3] {
            lut = lut.resample(low, high);
        }
        Ok((title, lut))
    }
    fn resample(&self, low: Rgb, high: Rgb) -> Self {
        let nodes = (0..STORED.pow(3))
            .map(|i| {
                let at = [i % STORED, i / STORED % STORED, i / STORED / STORED];
                let [r, g, b] = self.sample(std::array::from_fn(|k| {
                    (at[k] as f32 / (STORED - 1) as f32 - low[k]) / (high[k] - low[k])
                }));
                [r, g, b, 0.]
            })
            .collect();
        Self {
            size: STORED,
            nodes,
        }
    }
    pub fn sample(&self, rgb: Rgb) -> Rgb {
        tetrahedral(&self.nodes, self.size, rgb.map(|v| axis(v, self.size)))
    }
    #[cfg(test)]
    pub fn size(&self) -> usize {
        self.size
    }
}

/// A film stock measured by someone else. See luts/ATTRIBUTION.txt.
struct Stock {
    id: &'static str,
    name: &'static str,
    subtitle: &'static str,
    grain: i16,
    mono: bool,
    data: &'static [u8],
    table: OnceLock<CubeLut>,
}
impl Stock {
    // Decoded on first use, so startup never waits for a table.
    fn table(&self) -> &CubeLut {
        self.table
            .get_or_init(|| CubeLut::from_lut16(self.data).expect("Bundled LUT is valid"))
    }
}
macro_rules! stock {
    ($id:literal, $name:literal, $file:literal, $grain:literal, $mono:literal, $subtitle:literal) => {
        Stock {
            id: $id,
            name: $name,
            subtitle: $subtitle,
            grain: $grain,
            mono: $mono,
            data: include_bytes!(concat!("../luts/", $file, ".lut16")),
            table: OnceLock::new(),
        }
    };
}
#[rustfmt::skip]
static STOCKS: [Stock; 16] = [
    stock!("lut_pro_400h", "Fuji Pro 400H", "olut_P03_sl", 10, false,
        "Pastel wedding & portrait negative on Crystal Archive paper"),
    stock!("lut_portra_800", "Portra 800", "olut_P13_sl", 18, false,
        "Rich golden low-light portrait negative on Endura paper"),
    stock!("lut_ultramax_400", "UltraMax 400", "olut_D18_sl", 16, false,
        "Warm, punchy everyday 35mm family film"),
    stock!("lut_c200", "Fujicolor C200", "olut_D10_sl", 12, false,
        "Crisp sunny 35mm with classic Fuji greens"),
    stock!("lut_kodachrome_64", "Kodachrome 64", "olut_S16_sl", 8, false,
        "Iconic heirloom slide film with rich archival tones"),
    stock!("lut_ektachrome_100d", "Ektachrome 100D", "olut_S11_sl", 8, false,
        "Clean daylight slide film with crisp blues"),
    stock!("lut_provia_100f", "Provia 100F", "olut_S06_sl", 6, false,
        "Balanced, true-to-life pro slide film"),
    stock!("lut_vision3_250d", "Vision3 250D", "olut_C12_sl", 12, false,
        "Daylight cinema film printed on Kodak 2383"),
    stock!("lut_vision3_500t", "Vision3 500T", "olut_C13_sl", 18, false,
        "Tungsten cinema film printed on Kodak 2383"),
    stock!("lut_eterna_500", "Fuji Eterna 500", "olut_C01_sl", 14, false,
        "Soft, understated cinema palette on 2383 print"),
    stock!("lut_fp100c", "Fuji FP-100C", "olut_I02_sl", 10, false,
        "Classic peel-apart instant pack film"),
    stock!("lut_double_x", "Double-X 5222", "olut_B14_sl", 22, true,
        "Classic motion-picture monochrome on Polymax paper"),
    stock!("lut_astia_100f", "Fuji Astia 100F", "olut_S05_rt", 6, false,
        "Soft, flattering portrait slide film with clean whites"),
    stock!("lut_acros_100", "Acros 100", "olut_B04_rt", 12, true,
        "Crisp, fine-grained Japanese monochrome"),
    stock!("lut_polaroid_690", "Polaroid 690", "olut_I09_rt", 14, false,
        "Warm nostalgic instant film tones"),
    stock!("lut_agfa_vista", "Agfa Vista 200", "olut_D03_rt", 14, false,
        "Lively European consumer film with punchy reds"),
];
fn stock(id: &str) -> Option<&'static Stock> {
    STOCKS.iter().find(|s| s.id == id)
}

// ---- Rendering ----

const ZONES: [f32; 5] = [0.075, 0.25, 0.5, 0.75, 0.925];
fn zone(values: &[f32; 5], l: f32) -> f32 {
    let i = (1..4).find(|&i| l < ZONES[i]).unwrap_or(4) - 1;
    let t = ((l - ZONES[i]) / (ZONES[i + 1] - ZONES[i])).clamp(0., 1.);
    mix(values[i], values[i + 1], t)
}
// Sectors are centered on multiples of 30 degrees and blend into each other.
fn sector(values: &[f32; 12], hue: f32) -> f32 {
    let x = hue.rem_euclid(TAU) * 12. / TAU;
    let i = x as usize;
    mix(
        values[i % 12],
        values[(i + 1) % 12],
        smoothstep(0., 1., x - i as f32),
    )
}

/// One shape for film stocks and matched looks.
struct Look {
    curve: Curve<11>,
    tone: f32,
    mono: f32,
    sensitivity: Rgb,
    zone_a: [f32; 5],
    zone_b: [f32; 5],
    sat: f32,
    hue_sat: [f32; 12],
    hue_shift: [f32; 12],
    hue_lum: [f32; 12],
}
impl Look {
    fn film(f: &Film) -> Self {
        let curve = Curve::new(FILM_ANCHORS, f.curve);
        let x = std::array::from_fn(|i| i as f32 / 10.);
        let zones = |k: usize| {
            [
                f.shadow[k] * 0.8,
                f.shadow[k],
                f.midtone[k],
                f.highlight[k],
                f.highlight[k] * 0.7,
            ]
        };
        Self {
            curve: Curve::new(x, x.map(|v| curve.at(v))),
            tone: 1.,
            mono: f.mono.is_some() as u8 as f32,
            sensitivity: f.mono.unwrap_or_default(),
            zone_a: zones(0),
            zone_b: zones(1),
            sat: f.sat,
            hue_sat: f.hue_sat,
            hue_shift: f.hue_shift.map(f32::to_radians),
            hue_lum: f.hue_lum,
        }
    }
    fn matched(m: &MatchLook, tone: f32) -> Self {
        let mut x = [0.; 11];
        let mut y = [0.; 11];
        x[1..10].copy_from_slice(&ANCHORS);
        y[1..10].copy_from_slice(&m.l_curve);
        x[10] = 1.;
        y[0] = (y[1] - 0.008).max(0.);
        y[10] = (y[9] + 0.01).min(1.);
        Self {
            curve: Curve::new(x, y),
            tone,
            mono: m.mono,
            sensitivity: [0.25, 0.67, 0.08],
            zone_a: m.zone_a,
            zone_b: m.zone_b,
            sat: m.global_sat,
            hue_sat: m.hue_sat,
            hue_shift: m.hue_shift,
            hue_lum: m.hue_lum,
        }
    }
    fn apply(&self, linear: Rgb, [l, a, b]: Lab) -> Lab {
        let [r, g, bl] = self.sensitivity;
        let silver = (r * linear[0] + g * linear[1] + bl * linear[2]).cbrt();
        let l = mix(l, silver, self.mono);
        let mut out = mix(l, self.curve.at(l), self.tone);
        let (mut x, mut y) = (0., 0.);
        let color = 1. - self.mono;
        let chroma = a.hypot(b);
        if color > 0. && chroma > 0.00001 {
            let hue = b.atan2(a);
            // The hue of a nearly neutral pixel is mostly noise.
            out += sector(&self.hue_lum, hue) * (chroma * 10.).min(1.) * color * self.tone;
            let chroma = chroma * self.sat * sector(&self.hue_sat, hue) * color;
            let (sin, cos) = (hue + sector(&self.hue_shift, hue)).sin_cos();
            (x, y) = (cos * chroma, sin * chroma);
        }
        let out = out.clamp(0., 1.);
        [
            out,
            x + zone(&self.zone_a, out),
            y + zone(&self.zone_b, out),
        ]
    }
}

/// All color stages for one recipe. Works on sRGB values from 0 to 1.
struct Pipeline<'a> {
    recipe: &'a PresetRecipe,
    look: Option<Look>,
    table: Option<&'a CubeLut>,
    wheels: Option<[ColorWheel; 3]>,
}
impl<'a> Pipeline<'a> {
    fn new(recipe: &'a PresetRecipe, custom: Option<&'a CubeLut>) -> Self {
        let (mut look, mut table) = (None, None);
        if recipe.look_active() {
            if let Some(m) = &recipe.match_look {
                look = Some(Look::matched(m, recipe.match_tone as f32 / 100.));
            } else if recipe.custom_lut.is_some() {
                table = custom;
            } else {
                look = film(&recipe.look).map(Look::film);
                table = stock(&recipe.look).map(Stock::table);
            }
        }
        let wheels = recipe.wheels();
        Self {
            recipe,
            look,
            table,
            wheels: wheels.iter().any(ColorWheel::active).then_some(wheels),
        }
    }
    // The same arithmetic as `Edit::tone`, plus tint. Black and white comes last.
    fn base(&self, rgb: Rgb) -> Rgb {
        let e = self.recipe;
        let exposure = 2f32.powf(e.exposure as f32 / 220.);
        let contrast = 2f32.powf(e.contrast as f32 / 100.);
        let (temp, tint) = (e.warmth as f32 * 0.002, e.tint as f32);
        let magenta = 1. + tint * 0.0016;
        let r = rgb[0] * 255. * exposure * (1. + temp) * magenta;
        let g = rgb[1] * 255. * exposure * (1. - tint * 0.0007);
        let b = rgb[2] * 255. * exposure * (1. - temp) * magenta;
        let lum = r * 0.2126 + g * 0.7152 + b * 0.0722;
        let l = (lum / 255.).clamp(0., 1.);
        let adjust = e.shadows as f32 * 0.01 * (1. - l) * (1. - l) * (l * 5.).min(1.)
            + e.highlights as f32 * 0.01 * l * l;
        let mid = (lum - 118.) * contrast + 118. + adjust * 90.;
        let chroma = (r.max(g).max(b) - r.min(g).min(b)) / 255.;
        let factor = contrast
            * (1. + e.saturation as f32 * 0.01)
            * (1. + e.vibrance as f32 * 0.01 * (1. - chroma).max(0.));
        [r, g, b].map(|v| ((mid + (v - lum) * factor) / 255.).clamp(0., 1.))
    }
    fn shade(&self, rgb: Rgb) -> Rgb {
        let mut rgb = self.base(rgb);
        if self.look.is_some()
            || self.table.is_some()
            || self.wheels.is_some()
            || self.recipe.fade != 0
        {
            let linear = rgb.map(to_linear);
            let mut from = lab_from_linear(linear);
            let mut lab = from;
            let strength = self.recipe.look_strength as f32 / 100.;
            if let Some(look) = &self.look {
                let to = look.apply(linear, lab);
                lab = std::array::from_fn(|i| mix(lab[i], to[i], strength));
            } else if let Some(table) = self.table {
                let to = lab_from_linear(table.sample(rgb).map(to_linear));
                lab = std::array::from_fn(|i| mix(lab[i], to[i], strength));
                // A table's own vivid colors are deliberate, so clipping leaves them alone.
                from = lab;
            }
            if let Some(wheels) = &self.wheels {
                let weights = |l: f32| {
                    let l = l.clamp(0., 1.);
                    [(1. - l).powf(2.2), 4. * l * (1. - l), l.powf(2.2)]
                };
                let tint = weights(lab[0]);
                for (i, wheel) in wheels.iter().enumerate() {
                    let [a, b] = wheel.cast();
                    lab[1] += a * tint[i];
                    lab[2] += b * tint[i];
                    // One zone after another, so opposite settings never invert tones.
                    lab[0] += wheel.lum as f32 * 0.0022 * weights(lab[0])[i];
                }
            }
            let l = lab[0].clamp(0., 1.);
            lab[0] = l + self.recipe.fade as f32 * 0.003 * (1. - l).powi(3);
            rgb = soft_clip(lab, from);
        }
        if self.recipe.mono {
            rgb = [rgb[0] * 0.2126 + rgb[1] * 0.7152 + rgb[2] * 0.0722; 3];
        }
        rgb
    }
}

fn threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 6))
        .unwrap_or(4)
}
// Low enough that drafts drawn while dragging a slider also use every thread.
// Swatches stay on one, since several render at once.
const PARALLEL: usize = 200_000;
/// Runs `work` over whole rows, in parallel for large images.
fn for_rows(img: &mut RgbImage, work: impl Fn(&mut [u8], usize) + Sync) {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let raw = img.as_mut();
    if w * h < PARALLEL {
        return work(raw, 0);
    }
    let rows = h.div_ceil(threads());
    std::thread::scope(|scope| {
        for (n, chunk) in raw.chunks_mut(rows * w * 3).enumerate() {
            let work = &work;
            scope.spawn(move || work(chunk, n * rows));
        }
    });
}

struct Lut {
    size: usize,
    // Red varies fastest. Values are 0 to 255. The fourth lane is padding.
    nodes: Vec<[f32; 4]>,
}
impl Lut {
    fn new(size: usize, pipeline: &Pipeline, parallel: bool) -> Self {
        let mut nodes = vec![[0f32; 4]; size * size * size];
        let plane = size * size;
        let fill = |out: &mut [[f32; 4]], first: usize| {
            let scale = 1. / (size - 1) as f32;
            for (i, node) in out.iter_mut().enumerate() {
                let i = i + first;
                let rgb = [i % size, i / size % size, i / plane].map(|v| v as f32 * scale);
                let [r, g, b] = pipeline.shade(rgb).map(|v| v * 255.);
                *node = [r, g, b, 0.];
            }
        };
        if parallel {
            let chunk = size.div_ceil(threads()) * plane;
            std::thread::scope(|scope| {
                for (n, out) in nodes.chunks_mut(chunk).enumerate() {
                    let fill = &fill;
                    scope.spawn(move || fill(out, n * chunk));
                }
            });
        } else {
            fill(&mut nodes, 0);
        }
        Self { size, nodes }
    }
    fn apply(&self, img: &mut RgbImage) {
        let n = self.size;
        let axis: [(usize, f32); 256] = std::array::from_fn(|i| {
            let x = (i * (n - 1)) as f32 / 255.;
            let cell = (x as usize).min(n - 2);
            (cell, x - cell as f32)
        });
        for_rows(img, |raw, _| {
            for p in raw.chunks_exact_mut(3) {
                let axes = [p[0], p[1], p[2]].map(|v| axis[v as usize]);
                for (out, v) in p.iter_mut().zip(tetrahedral(&self.nodes, n, axes)) {
                    *out = (v + 0.5) as u8;
                }
            }
        });
    }
}
/// Applies every color stage except grain. `quick` uses a coarser table. `custom` is the
/// table behind `recipe.custom_lut`.
pub fn render(img: &mut RgbImage, recipe: &PresetRecipe, quick: bool, custom: Option<&CubeLut>) {
    let size = if quick { 21 } else { 33 };
    let parallel = img.width() as usize * img.height() as usize >= PARALLEL;
    Lut::new(size, &Pipeline::new(recipe, custom), parallel).apply(img);
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed;
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    h as f32 * (2. / u32::MAX as f32) - 1.
}
// Coordinates are positive, so truncation is a cheap floor.
fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (i, j) = (x as i32, y as i32);
    let (u, v) = (x - i as f32, y - j as f32);
    mix(
        mix(hash(i, j, seed), hash(i + 1, j, seed), u),
        mix(hash(i, j + 1, seed), hash(i + 1, j + 1, seed), u),
        v,
    )
}
/// Repeatable film grain. Its size follows the frame, so a full-size export
/// matches the preview, and pure black and white stay clean.
pub fn apply_grain(img: &mut RgbImage, amount: i16) {
    if amount <= 0 {
        return;
    }
    const CELLS: f32 = 1500.;
    let (w, h) = img.dimensions();
    let step = CELLS / w.max(h) as f32;
    // A small preview pixel averages several grains.
    let strength = amount as f32 * 0.62 * step.recip().clamp(0.35, 1.);
    for_rows(img, |raw, top| {
        for (row, line) in raw.chunks_exact_mut(w as usize * 3).enumerate() {
            let y = ((top + row) as f32 + 0.5) * step;
            for (i, p) in line.chunks_exact_mut(3).enumerate() {
                let l = (p[0] as f32 * 0.2126 + p[1] as f32 * 0.7152 + p[2] as f32 * 0.0722) / 255.;
                let light = 1. - l;
                let weight = 4. * l * light * (0.8 + 0.5 * light * light);
                if weight < 0.004 {
                    continue;
                }
                let x = (i as f32 + 0.5) * step;
                // Turn and enlarge the second layer to break up the sampling grid.
                let grain = noise(x, y, 0x51ED) * 0.68
                    + noise(x * 0.36 + y * 0.27, y * 0.36 - x * 0.27 + CELLS, 0xA7C3) * 0.42;
                let delta = grain * weight * strength + 0.5;
                for v in p {
                    *v = (*v as f32 + delta) as u8;
                }
            }
        }
    });
}

// ---- Look matching ----

const BANDS: [f32; 6] = [0., 0.15, 0.35, 0.65, 0.85, 1.01];

/// What one sample contributes. Every sample counts equally, whatever its size.
struct Sample {
    tones: [f32; 9],
    zones: [[f32; 2]; 5],
    mono: f32,
    sat: f32,
    hue_sat: [f32; 12],
    hue_shift: [f32; 12],
    hue_lum: [f32; 12],
    // Share of the sample's color and average Oklab value per hue.
    share: [f32; 12],
    color: [Lab; 12],
}
fn percentile(sorted: &[f32], percent: f32) -> f32 {
    sorted[((sorted.len() - 1) as f32 * percent / 100.).round() as usize]
}
fn sorted(values: impl Iterator<Item = f32>) -> Vec<f32> {
    let mut v: Vec<f32> = values.collect();
    v.sort_unstable_by(f32::total_cmp);
    v
}
/// The tint of a tonal range. Neutral areas decide most of it, and the most colorful
/// fifth is left out, so one bright jacket does not become the grade.
fn cast(pixels: &[Lab]) -> [f32; 2] {
    let limit = percentile(&sorted(pixels.iter().map(|p| p[1].hypot(p[2]))), 80.);
    let mut neutral = [0f64; 3];
    let mut trimmed = [0f64; 3];
    for &[_, a, b] in pixels {
        let chroma = a.hypot(b);
        let w = 1. / (1. + (chroma / 0.12).powi(2)) as f64;
        neutral[0] += a as f64 * w;
        neutral[1] += b as f64 * w;
        neutral[2] += w;
        if chroma <= limit {
            trimmed[0] += a as f64;
            trimmed[1] += b as f64;
            trimmed[2] += 1.;
        }
    }
    std::array::from_fn(|i| {
        (neutral[i] / neutral[2] * 0.6 + trimmed[i] / trimmed[2] * 0.4) as f32
    })
}
fn measure(img: &RgbImage) -> Sample {
    let side = img.width().max(img.height());
    let small;
    let img = if side > 400 {
        let dim = |n: u32| (n * 400 / side).max(1);
        small = imageops::resize(
            img,
            dim(img.width()),
            dim(img.height()),
            imageops::FilterType::Triangle,
        );
        &small
    } else {
        img
    };
    let linear: [f32; 256] = std::array::from_fn(|i| to_linear(i as f32 / 255.));
    let pixels: Vec<Lab> = img
        .pixels()
        .map(|p| lab_from_linear(p.0.map(|v| linear[v as usize])))
        .collect();
    let total = pixels.len() as f32;

    let lightness = sorted(pixels.iter().map(|p| p[0]));
    let tones = [1., 5., 15., 30., 50., 70., 85., 95., 99.].map(|p| percentile(&lightness, p));

    // Ranges the sample barely contains lean on its overall tint.
    let overall = cast(&pixels).map(|v| v * 0.7);
    let raw: [[f32; 2]; 5] = std::array::from_fn(|z| {
        let band: Vec<Lab> = pixels
            .iter()
            .filter(|p| p[0] >= BANDS[z] && p[0] < BANDS[z + 1])
            .copied()
            .collect();
        if band.is_empty() {
            return overall;
        }
        let tint = cast(&band);
        let support = (band.len() as f32 / total / 0.03).min(1.);
        std::array::from_fn(|i| mix(overall[i], tint[i], support))
    });
    let zones: [[f32; 2]; 5] = std::array::from_fn(|z| {
        let (below, above) = (raw[z.saturating_sub(1)], raw[(z + 1).min(4)]);
        let mut v: [f32; 2] =
            std::array::from_fn(|i| raw[z][i] * 0.76 + (below[i] + above[i]) * 0.12);
        // Beyond a strong grade, the subject itself is probably that color.
        let size = v[0].hypot(v[1]);
        if size > 0.07 {
            v = v.map(|x| x * (0.07 + (size - 0.07) * 0.5) / size);
        }
        v
    });

    // Chroma along one axis is a toned monochrome as long as it tracks lightness.
    let chroma = percentile(&sorted(pixels.iter().map(|p| p[1].hypot(p[2]))), 90.);
    let mut moments = [0f64; 3];
    for &[_, a, b] in &pixels {
        moments[0] += (a * a) as f64;
        moments[1] += (b * b) as f64;
        moments[2] += (a * b) as f64;
    }
    let axis = (0.5 * (2. * moments[2]).atan2(moments[0] - moments[1])) as f32;
    let (sin, cos) = axis.sin_cos();
    let spread = percentile(&sorted(pixels.iter().map(|p| (p[2] * cos - p[1] * sin).abs())), 90.);
    let tints = [zones.map(|z| z[0]), zones.map(|z| z[1])];
    let own = [raw.map(|z| z[0]), raw.map(|z| z[1])];
    let uneven = percentile(
        &sorted(pixels.iter().map(|&[l, a, b]| {
            (a - zone(&own[0], l)).hypot(b - zone(&own[1], l))
        })),
        90.,
    );
    let fall = |v: f32, full: f32, none: f32| 1. - smoothstep(full, none, v);
    let toned = fall(spread, 0.007, 0.018) * fall(uneven, 0.018, 0.04) * fall(chroma, 0.11, 0.16);
    let mono = fall(chroma, 0.012, 0.03).max(toned);

    // Measure color strength and hue after taking the grade's own tint away.
    let clean: Vec<Lab> = pixels
        .iter()
        .map(|&[l, a, b]| [l, a - zone(&tints[0], l), b - zone(&tints[1], l)])
        .collect();
    let strength = sorted(clean.iter().map(|p| p[1].hypot(p[2])));
    let ratio = percentile(&strength, 75.) / 0.055 * 0.5 + percentile(&strength, 90.) / 0.1 * 0.5;
    let sat = ratio.powf(0.6).clamp(0.35 * (1. - mono), 1.55);

    let mut sums = [[0f64; 5]; 12]; // weight, chroma, hue offset, lightness, count
    let mut color = [[0f64; 3]; 12];
    for (&[l, a, b], original) in clean.iter().zip(&pixels) {
        let chroma = a.hypot(b);
        if chroma < 0.025 {
            continue;
        }
        let x = b.atan2(a).rem_euclid(TAU) * 12. / TAU;
        let i = x.round() as usize;
        let w = chroma as f64;
        let s = &mut sums[i % 12];
        s[0] += w;
        s[1] += w * w;
        // Pixels sit within half a sector of its center, so a plain mean is circular.
        s[2] += w * (x - i as f32) as f64;
        s[3] += w * l as f64;
        s[4] += 1.;
        for k in 0..3 {
            color[i % 12][k] += w * original[k] as f64;
        }
    }
    let sum = |k: usize| sums.iter().map(|s| s[k]).sum::<f64>();
    let weight = sum(0).max(1e-9);
    let (mean_chroma, mean_light) = ((sum(1) / weight) as f32, (sum(3) / weight) as f32);
    let colorful = (sum(4) as f32 / total / 0.05).min(1.) * (1. - mono);
    let mut hue_sat = [1.; 12];
    let mut hue_shift = [0.; 12];
    let mut hue_lum = [0.; 12];
    let share = sums.map(|s| (s[0] / weight) as f32 * colorful);
    for i in 0..12 {
        let [w, c, h, l, _] = sums[i];
        if w == 0. {
            continue;
        }
        let trust = ((w / weight) as f32 / 0.06).min(1.) * colorful;
        let relative = ((c / w) as f32 / mean_chroma).clamp(0.35, 2.).powf(0.6);
        hue_sat[i] = 1. + (relative - 1.) * 0.8 * trust;
        hue_shift[i] = ((h / w) as f32 * TAU / 12. * 1.2 * trust).clamp(-0.38, 0.38);
        // Yellow is naturally lighter than blue.
        let natural = 0.07 * (i as f32 * PI / 6. - 1.75).cos();
        hue_lum[i] = (((l / w) as f32 - mean_light - natural) * 0.3 * trust).clamp(-0.09, 0.09);
    }
    let ease = |v: [f32; 12]| -> [f32; 12] {
        std::array::from_fn(|i| v[i] * 0.64 + (v[(i + 11) % 12] + v[(i + 1) % 12]) * 0.18)
    };
    Sample {
        tones,
        zones,
        mono,
        sat,
        hue_sat: ease(hue_sat),
        hue_shift: ease(hue_shift),
        hue_lum: ease(hue_lum),
        share,
        color: std::array::from_fn(|i| {
            color[i].map(|v| (v / sums[i][0].max(1e-9)) as f32)
        }),
    }
}
// Where those percentiles really sit in an ungraded photo. Measuring from here means
// an ordinary sample barely changes tone, and only a real fade lifts the blacks.
const TYPICAL: [f32; 9] = [0.13, 0.18, 0.25, 0.34, 0.47, 0.62, 0.76, 0.88, 0.96];
/// Keep the sample's fade, key and contrast without letting a night scene or a
/// snow scene crush or blow out whatever photo it is applied to.
fn tone_curve(tones: [f32; 9]) -> [f32; 9] {
    let mut target: [f32; 9] = std::array::from_fn(|i| {
        // Key and highlights depend on the scene as much as on the grade.
        let trust = if i < 2 { 0.78 } else { 0.55 };
        let v = ANCHORS[i] + (tones[i] - TYPICAL[i]) * trust;
        v.clamp((ANCHORS[i] - 0.16).max(0.), (ANCHORS[i] + 0.19).min(1.))
    });
    target[8] = target[8].max(0.87);
    let middle = target[4].clamp(ANCHORS[4] - 0.14, ANCHORS[4] + 0.14);
    let excess = target[4] - middle;
    for (v, x) in target.iter_mut().zip(ANCHORS) {
        *v -= excess * (1. - (x - ANCHORS[4]).abs() * 1.9).max(0.);
    }
    let mut out = target;
    out[4] = middle;
    let step = |from: usize, to: usize, rise: f32| {
        let dx = ANCHORS[to] - ANCHORS[from];
        rise.clamp(dx * 0.45, dx * 2.2)
    };
    for i in 4..8 {
        out[i + 1] = (out[i] + step(i, i + 1, target[i + 1] - out[i])).min(1.);
    }
    for i in (0..4).rev() {
        out[i] = (out[i + 1] - step(i, i + 1, out[i + 1] - target[i])).max(0.);
    }
    out
}
fn hex(lab: Lab) -> String {
    let [r, g, b] = soft_clip(lab, lab).map(|v| (v * 255.).round() as u8);
    format!("#{r:02X}{g:02X}{b:02X}")
}
fn summarize(look: &MatchLook) -> String {
    let tint = |z: usize| {
        let (a, b) = (look.zone_a[z], look.zone_b[z]);
        match () {
            _ if b > 0.012 => Some("Warm"),
            _ if b < -0.010 => Some("Cool"),
            _ if a > 0.012 => Some("Rosy"),
            _ if a < -0.012 => Some("Green"),
            _ => None,
        }
    };
    let c = &look.l_curve;
    let contrast = (c[6] - c[2]) / (ANCHORS[6] - ANCHORS[2]);
    let mut parts: Vec<String> = vec![];
    if look.mono > 0.6 {
        parts.push(
            match contrast {
                c if c > 1.1 => "High-contrast monochrome",
                c if c < 0.88 => "Soft monochrome",
                _ => "Classic monochrome",
            }
            .into(),
        );
        if let Some(t) = tint(2) {
            parts.push(format!("{t} tint"));
        }
    } else {
        match (tint(3), tint(1)) {
            (Some(h), Some(s)) if h == s => parts.push(format!("{h} overall tone")),
            (h, s) => {
                parts.extend(h.map(|t| format!("{t} highlights")));
                parts.extend(s.map(|t| format!("{t} shadows")));
            }
        }
        if contrast > 1.12 {
            parts.push("Strong contrast".into());
        } else if contrast < 0.86 {
            parts.push("Gentle contrast".into());
        }
        let greens = (look.hue_sat[4] + look.hue_sat[5]) * 0.5 * look.global_sat;
        if look.global_sat < 0.72 {
            parts.push("Muted color".into());
        } else if look.global_sat > 1.2 {
            parts.push("Vivid color".into());
        } else if greens < 0.72 {
            parts.push("Muted greens".into());
        }
    }
    if c[0] > 0.055 {
        parts.push("Soft fade".into());
    } else if c[4] > ANCHORS[4] + 0.07 {
        parts.push("Bright and airy".into());
    } else if c[4] < ANCHORS[4] - 0.07 {
        parts.push("Deep and moody".into());
    }
    if parts.is_empty() {
        return "Natural, balanced color".into();
    }
    parts.join(" · ")
}
pub fn analyze_samples(images: &[RgbImage], label: String) -> Result<MatchLook> {
    ensure!(!images.is_empty(), "Choose at least one sample photo");
    ensure!(images.len() <= 16, "Use up to 16 sample photos");
    ensure!(
        images.iter().all(|i| i.width() > 0 && i.height() > 0),
        "Choose a readable sample photo"
    );
    let samples: Vec<Sample> = images.iter().map(measure).collect();
    let mean = |pick: &dyn Fn(&Sample) -> f32| {
        (samples.iter().map(|s| pick(s) as f64).sum::<f64>() / samples.len() as f64) as f32
    };
    // Four decimals keep recipes short and their cache tags stable.
    let tidy = |v: f32| ((v as f64 * 1e4).round() / 1e4) as f32;
    let average = |pick: &dyn Fn(&Sample) -> f32, limit: f32| tidy(mean(pick).clamp(-limit, limit));

    let mut look = MatchLook {
        version: 1,
        label: label.trim().chars().take(80).collect(),
        summary: String::new(),
        swatches: Default::default(),
        l_curve: tone_curve(std::array::from_fn(|i| mean(&|s| s.tones[i]))).map(tidy),
        zone_a: std::array::from_fn(|i| average(&|s| s.zones[i][0], 0.18)),
        zone_b: std::array::from_fn(|i| average(&|s| s.zones[i][1], 0.18)),
        global_sat: average(&|s| s.sat, 1.55),
        hue_sat: std::array::from_fn(|i| average(&|s| s.hue_sat[i], 2.)),
        hue_shift: std::array::from_fn(|i| average(&|s| s.hue_shift[i], 0.38)),
        hue_lum: std::array::from_fn(|i| average(&|s| s.hue_lum[i], 0.09)),
        mono: average(&|s| s.mono, 1.),
    };
    let graded = |l: f32| [l, zone(&look.zone_a, l), zone(&look.zone_b, l)];
    let shares: [f32; 12] = std::array::from_fn(|i| mean(&|s| s.share[i]));
    let top = (0..12)
        .max_by(|&a, &b| shares[a].total_cmp(&shares[b]))
        .context("Missing color")?;
    let accent = if look.mono > 0.6 || shares[top] < 0.01 {
        graded(look.l_curve[5])
    } else {
        std::array::from_fn(|k| mean(&|s| s.color[top][k] * s.share[top]) / shares[top])
    };
    look.swatches = [
        hex(graded(look.l_curve[2])),
        hex(graded(look.l_curve[4])),
        hex(graded(look.l_curve[7])),
        hex(accent),
    ];
    look.summary = summarize(&look);
    look.validate()?;
    Ok(look)
}
