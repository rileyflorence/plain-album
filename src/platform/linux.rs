use crate::media;
use anyhow::{Context, Result, bail, ensure};
use image::{ImageReader, Limits, RgbImage, imageops};
use std::{
    ffi::CString,
    fs,
    io::{self, ErrorKind},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    time::SystemTime,
};
use tao::{
    platform::unix::WindowExtUnix,
    window::{Icon, Window, WindowBuilder},
};
use wry::{WebContext, WebView, WebViewBuilder, WebViewBuilderExtUnix};

const MAX_PIXELS: u64 = 200_000_000;
static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn default_data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_DATA_HOME").filter(|s| !s.is_empty()) {
        PathBuf::from(dir).join("plain-album")
    } else if let Some(home) = std::env::var_os("HOME").filter(|s| !s.is_empty()) {
        PathBuf::from(home).join(".local/share/plain-album")
    } else {
        PathBuf::from("plain-album")
    }
}

pub fn default_sources() -> &'static [(&'static str, bool)] {
    &[]
}

pub fn thread_init() {}

pub fn is_regular_entry(md: &fs::Metadata) -> bool {
    !md.file_type().is_symlink()
}

fn cstring(path: &Path) -> Result<CString> {
    CString::new(path.as_os_str().as_bytes()).context("Path contains a null byte")
}

pub fn volume_serial(path: &Path) -> Result<u32> {
    let c_path = cstring(path)?;
    let mut st: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c_path.as_ptr(), &mut st) } != 0 {
        return Err(io::Error::last_os_error().into());
    }
    let mut bytes = [0u8; 8];
    let n = std::mem::size_of_val(&st.f_fsid).min(8);
    unsafe {
        std::ptr::copy_nonoverlapping(
            (&st.f_fsid as *const libc::fsid_t).cast::<u8>(),
            bytes.as_mut_ptr(),
            n,
        );
    }
    let folded = u32::from_ne_bytes(bytes[0..4].try_into().unwrap())
        ^ u32::from_ne_bytes(bytes[4..8].try_into().unwrap());
    if folded != 0 {
        return Ok(folded);
    }
    use std::os::unix::fs::MetadataExt;
    let dev = fs::metadata(path)?.dev();
    Ok((dev as u32) ^ ((dev >> 32) as u32))
}

pub fn free_space(dir: &Path) -> Result<u64> {
    let c_path = cstring(dir)?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c_path.as_ptr(), &mut st) } != 0 {
        return Err(io::Error::last_os_error().into());
    }
    let unit = if st.f_frsize > 0 {
        st.f_frsize
    } else {
        st.f_bsize
    };
    Ok((st.f_bavail as u64).saturating_mul(unit as u64))
}

fn unescape_mount_path(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && i + 3 < bytes.len()
            && bytes[i + 1..i + 4].iter().all(|b| (b'0'..=b'7').contains(b))
        {
            let val = (bytes[i + 1] - b'0') * 64
                + (bytes[i + 2] - b'0') * 8
                + (bytes[i + 3] - b'0');
            out.push(val);
            i += 4;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn camera_cards() -> Vec<String> {
    let Ok(mounts) = fs::read_to_string("/proc/mounts") else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for line in mounts.lines() {
        let Some(field) = line.split_whitespace().nth(1) else {
            continue;
        };
        let mp = unescape_mount_path(field);
        if (mp.starts_with("/run/media/") || mp.starts_with("/media/") || mp.starts_with("/mnt/"))
            && Path::new(&mp).join("DCIM").is_dir()
        {
            found.push(mp);
        }
    }
    found.sort();
    found.dedup();
    found
}

/// Moves `from` to `to` without replacing an existing file.
/// Returns `Ok(false)` when `to` already exists.
pub fn move_no_replace(from: &Path, to: &Path) -> Result<bool> {
    let from_c = cstring(from)?;
    let to_c = cstring(to)?;
    let rc = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            from_c.as_ptr(),
            libc::AT_FDCWD,
            to_c.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if rc == 0 {
        return Ok(true);
    }
    let err = io::Error::last_os_error();
    match err.raw_os_error() {
        Some(libc::EEXIST) => Ok(false),
        Some(libc::ENOSYS | libc::EINVAL | libc::EOPNOTSUPP) => match fs::hard_link(from, to) {
            Ok(()) => {
                let _ = fs::remove_file(from);
                Ok(true)
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(false),
            Err(e)
                if matches!(
                    e.raw_os_error(),
                    Some(libc::EPERM | libc::EOPNOTSUPP | libc::EXDEV)
                ) =>
            {
                if to.exists() {
                    Ok(false)
                } else {
                    fs::rename(from, to)?;
                    Ok(true)
                }
            }
            Err(e) => Err(e.into()),
        },
        _ => Err(err.into()),
    }
}

fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for &b in path.as_os_str().as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                uri.push(b as char);
            }
            _ => {
                uri.push_str(&format!("%{b:02X}"));
            }
        }
    }
    uri
}

pub fn reveal_in_file_manager(path: &Path) -> Result<()> {
    let target = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let uri = file_uri(&target);
    let dbus = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--timeout",
            "3",
            "--dest",
            "org.freedesktop.FileManager1",
            "--object-path",
            "/org/freedesktop/FileManager1",
            "--method",
            "org.freedesktop.FileManager1.ShowItems",
            &format!("['{uri}']"),
            "",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if matches!(dbus, Ok(s) if s.success()) {
        return Ok(());
    }
    Command::new("xdg-open")
        .arg(path.parent().unwrap_or(path))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

struct TempFile(PathBuf);
impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn scale_down(img: RgbImage, max: u32) -> RgbImage {
    let (w, h) = img.dimensions();
    let factor = (max as f64 / w.max(h) as f64).min(1.0);
    if factor < 1.0 {
        let nw = ((w as f64 * factor).round() as u32).max(1);
        let nh = ((h as f64 * factor).round() as u32).max(1);
        imageops::resize(&img, nw, nh, imageops::FilterType::Triangle)
    } else {
        img
    }
}

fn validate_dims(w: u32, h: u32) -> Result<()> {
    ensure!(
        w > 0 && h > 0 && w as u64 * h as u64 <= MAX_PIXELS,
        "Image exceeds decoder limits"
    );
    Ok(())
}

fn decode_video(path: &Path, max: u32) -> Result<(RgbImage, (u32, u32))> {
    let vf = format!("scale='min({max},iw)':'min({max},ih)':force_original_aspect_ratio=decrease");
    for seek in [Some("0.5"), None] {
        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-v", "error", "-nostdin"]);
        if let Some(ts) = seek {
            cmd.args(["-ss", ts]);
        }
        let output = cmd
            .arg("-i")
            .arg(path)
            .args([
                "-frames:v",
                "1",
                "-vf",
                &vf,
                "-f",
                "image2pipe",
                "-vcodec",
                "mjpeg",
                "-q:v",
                "3",
                "pipe:1",
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .context("Could not run ffmpeg for video thumbnail")?;
        if output.status.success() && !output.stdout.is_empty() {
            let img = image::load_from_memory(&output.stdout)
                .context("Could not decode video frame")?
                .into_rgb8();
            let (w, h) = img.dimensions();
            validate_dims(w, h)?;
            return Ok((img, (w, h)));
        }
    }
    bail!("Could not extract video thumbnail with ffmpeg")
}

fn decode_heic(path: &Path, max: u32) -> Result<(RgbImage, (u32, u32))> {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp = TempFile(std::env::temp_dir().join(format!(
        "plain-album-heic-{}-{stamp}-{}.png",
        std::process::id(),
        TEMP_SEQ.fetch_add(1, Ordering::Relaxed)
    )));
    let mut img = None;
    for tool in ["heif-dec", "heif-convert"] {
        let _ = fs::remove_file(&tmp.0);
        let status = Command::new(tool)
            .arg(path)
            .arg(&tmp.0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if matches!(status, Ok(s) if s.success()) && tmp.0.is_file() {
            if let Ok(decoded) = ImageReader::open(&tmp.0)
                .and_then(|r| r.with_guessed_format())
                .map_err(anyhow::Error::from)
                .and_then(|r| Ok(r.decode()?.into_rgb8()))
            {
                img = Some(decoded);
                break;
            }
        }
    }
    let decoded = match img {
        Some(img) => img,
        None => {
            let output = Command::new("ffmpeg")
                .args(["-v", "error", "-nostdin", "-i"])
                .arg(path)
                .args(["-frames:v", "1", "-f", "image2pipe", "-vcodec", "png", "pipe:1"])
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .context("Could not decode HEIC image (install libheif or ffmpeg)")?;
            ensure!(
                output.status.success() && !output.stdout.is_empty(),
                "Could not decode HEIC image"
            );
            image::load_from_memory(&output.stdout)?.into_rgb8()
        }
    };
    let (w, h) = decoded.dimensions();
    validate_dims(w, h)?;
    // heif-dec, heif-convert, and ffmpeg already apply HEIF irot orientation.
    Ok((scale_down(decoded, max), (w, h)))
}

pub fn decode(
    path: &Path,
    orient: u32,
    max: u32,
    _prefer_thumbnail: bool,
) -> Result<(RgbImage, (u32, u32))> {
    if media::kind(path) == Some(true) {
        return decode_video(path, max);
    }
    if matches!(media::ext(path).as_str(), "heic" | "heif") {
        return decode_heic(path, max);
    }
    let (orig_w, orig_h) = ImageReader::open(path)?
        .with_guessed_format()?
        .into_dimensions()?;
    validate_dims(orig_w, orig_h)?;
    let mut reader = ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(32768);
    limits.max_image_height = Some(32768);
    limits.max_alloc = Some(1024 * 1024 * 1024);
    reader.limits(limits);
    let raw = reader.decode()?.into_rgb8();
    let (w, h) = raw.dimensions();
    validate_dims(w, h)?;
    let dimensions = if (5..=8).contains(&orient) {
        (h, w)
    } else {
        (w, h)
    };
    let scaled = scale_down(raw, max);
    let final_img = if (2..=8).contains(&orient) {
        let (sw, sh) = scaled.dimensions();
        let mut rotated = Vec::new();
        let (fw, fh) = media::orient_24bpp(scaled.as_raw(), sw, sh, orient, &mut rotated);
        RgbImage::from_raw(fw, fh, rotated).unwrap()
    } else {
        scaled
    };
    Ok((final_img, dimensions))
}

pub fn preview_jpeg(path: &Path, orient: u32, max: u32, q: u8) -> Result<Vec<u8>> {
    let (img, _) = decode(path, orient, max, false)?;
    encode_jpeg(&img, q)
}

pub fn encode_jpeg(img: &RgbImage, q: u8) -> Result<Vec<u8>> {
    media::jpeg_fallback(img, q)
}

pub fn window_icon() -> Option<Icon> {
    let img = image::load_from_memory(include_bytes!("../../ui/icon.png"))
        .ok()?
        .into_rgba8();
    let (w, h) = img.dimensions();
    Icon::from_rgba(img.into_raw(), w, h).ok()
}

pub fn configure_window(builder: WindowBuilder, _second: bool) -> WindowBuilder {
    builder.with_window_icon(window_icon())
}

pub fn web_context(home: &Path, second: bool) -> WebContext {
    if second {
        WebContext::new(None)
    } else {
        WebContext::new(Some(home.join("Interface")))
    }
}

pub fn build_webview(builder: WebViewBuilder<'_>, window: &Window) -> Result<WebView> {
    let vbox = window
        .default_vbox()
        .ok_or_else(|| anyhow::anyhow!("Missing GTK window container"))?;
    Ok(builder.build_gtk(vbox)?)
}

fn parse_hex_color(s: &str) -> Option<[u8; 3]> {
    let hex = s.trim().strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some([
        u8::from_str_radix(&hex[0..2], 16).ok()?,
        u8::from_str_radix(&hex[2..4], 16).ok()?,
        u8::from_str_radix(&hex[4..6], 16).ok()?,
    ])
}

fn fmt_hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn srgb_luminance([r, g, b]: [u8; 3]) -> f64 {
    let chan = |v: u8| {
        let c = v as f64 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * chan(r) + 0.7152 * chan(g) + 0.0722 * chan(b)
}

fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
    let la = srgb_luminance(a);
    let lb = srgb_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

fn mix_rgb(a: [u8; 3], b: [u8; 3], t: f64) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| (a[i] as f64 * (1.0 - t) + b[i] as f64 * t).round().clamp(0.0, 255.0) as u8)
}

pub fn parse_omarchy_colors(toml_text: &str) -> Option<crate::platform::SystemTheme> {
    let mut values = std::collections::HashMap::new();
    for line in toml_text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('[') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let vt = v.trim();
        let val = if let Some(q) = vt.chars().next().filter(|&c| c == '"' || c == '\'') {
            let inner = &vt[1..];
            match inner.find(q) {
                Some(end) => inner[..end].trim(),
                None => continue,
            }
        } else if vt.starts_with('#') {
            vt.split_whitespace().next().unwrap_or(vt)
        } else {
            vt.split_once('#').map_or(vt, |(b, _)| b).trim()
        };
        values.insert(key, val);
    }

    let bg = parse_hex_color(values.get("background")?)?;
    let fg = parse_hex_color(values.get("foreground")?)?;
    let accent = parse_hex_color(values.get("accent")?)?;

    let dark = match values.get("mode").copied() {
        Some("light") => false,
        Some("dark") => true,
        _ => srgb_luminance(bg) < 0.32,
    };

    let panel_candidate = if dark {
        values.get("lighter_background").and_then(|s| parse_hex_color(s))
    } else {
        values.get("dark_background").and_then(|s| parse_hex_color(s))
    };
    let panel = panel_candidate
        .filter(|&c| c != bg)
        .unwrap_or_else(|| mix_rgb(bg, fg, 0.06));

    let mid = values
        .get("light_foreground")
        .and_then(|s| parse_hex_color(s))
        .filter(|&c| contrast_ratio(c, bg) >= 4.5)
        .unwrap_or_else(|| mix_rgb(fg, bg, 0.14));

    let muted = values
        .get("dark_foreground")
        .and_then(|s| parse_hex_color(s))
        .filter(|&c| contrast_ratio(c, bg) >= 3.2)
        .unwrap_or_else(|| mix_rgb(fg, bg, 0.30));

    let soft = values
        .get("muted")
        .and_then(|s| parse_hex_color(s))
        .filter(|&c| contrast_ratio(c, bg) >= 2.6)
        .unwrap_or_else(|| mix_rgb(fg, bg, 0.42));

    let rule = mix_rgb(bg, fg, if dark { 0.16 } else { 0.14 });
    let tint = mix_rgb(bg, accent, if dark { 0.20 } else { 0.16 });
    let rail = mix_rgb(bg, fg, 0.36);

    let accent_fg = [bg, [0x11, 0x11, 0x11], [0xff, 0xff, 0xff]]
        .into_iter()
        .max_by(|&a, &b| {
            contrast_ratio(a, accent)
                .partial_cmp(&contrast_ratio(b, accent))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or(bg);

    Some(crate::platform::SystemTheme {
        dark,
        bg: fmt_hex(bg),
        panel: fmt_hex(panel),
        fg: fmt_hex(fg),
        mid: fmt_hex(mid),
        muted: fmt_hex(muted),
        soft: fmt_hex(soft),
        rule: fmt_hex(rule),
        accent: fmt_hex(accent),
        accent_fg: fmt_hex(accent_fg),
        tint: fmt_hex(tint),
        rail: fmt_hex(rail),
    })
}

fn omarchy_current_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|s| !s.is_empty())
                .map(|h| PathBuf::from(h).join(".local/state"))
        })?;
    Some(base.join("omarchy/current"))
}

pub fn system_theme() -> Option<crate::platform::SystemTheme> {
    let path = omarchy_current_dir()?.join("theme/colors.toml");
    let text = fs::read_to_string(path).ok()?;
    parse_omarchy_colors(&text)
}

pub fn watch_system_theme(
    on_change: impl Fn(Option<crate::platform::SystemTheme>) + Send + 'static,
) {
    let Some(current_dir) = omarchy_current_dir() else {
        return;
    };
    if !current_dir.is_dir() {
        return;
    }
    std::thread::spawn(move || {
        let fd = unsafe { libc::inotify_init1(libc::IN_CLOEXEC) };
        if fd < 0 {
            return;
        }
        let mask = libc::IN_CLOSE_WRITE
            | libc::IN_MOVED_TO
            | libc::IN_CREATE
            | libc::IN_DELETE_SELF
            | libc::IN_MOVE_SELF
            | libc::IN_ATTRIB;
        let add_watch = |path: &Path| -> libc::c_int {
            let Ok(c) = cstring(path) else { return -1 };
            unsafe { libc::inotify_add_watch(fd, c.as_ptr(), mask) }
        };
        let mut _w_current = add_watch(&current_dir);
        let theme_dir = current_dir.join("theme");
        let mut w_theme = add_watch(&theme_dir);
        let mut last = system_theme();
        let mut buf = [0u8; 4096];

        loop {
            let mut pfd = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let ready = unsafe { libc::poll(&mut pfd, 1, -1) };
            if ready < 0 {
                if io::Error::last_os_error().kind() == ErrorKind::Interrupted {
                    continue;
                }
                break;
            }
            if ready == 0 || (pfd.revents & libc::POLLIN) == 0 {
                continue;
            }
            let _ = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
            // Coalesce rapid symlink/file replacement bursts from theme switching.
            std::thread::sleep(std::time::Duration::from_millis(80));
            let mut drain = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            while unsafe { libc::poll(&mut drain, 1, 0) } > 0 {
                let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
                if n <= 0 {
                    break;
                }
            }
            if w_theme >= 0 {
                unsafe { libc::inotify_rm_watch(fd, w_theme) };
            }
            _w_current = add_watch(&current_dir);
            w_theme = add_watch(&theme_dir);
            let next = system_theme();
            if next != last {
                last = next.clone();
                on_change(next);
            }
        }
        unsafe { libc::close(fd) };
    });
}
