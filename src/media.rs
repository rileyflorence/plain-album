use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Local, NaiveDateTime};
use exif::{In, Tag, Value};
use image::{ImageEncoder, RgbImage, codecs::jpeg::JpegEncoder};
use std::{
    cell::RefCell,
    fs::{self, File},
    io::{BufReader, Read, Seek, SeekFrom},
    mem::ManuallyDrop,
    path::{Path, PathBuf},
    time::SystemTime,
};
use windows::{
    Win32::{
        Foundation::{GENERIC_READ, SIZE},
        Graphics::{Gdi::*, Imaging::*},
        Storage::FileSystem::*,
        System::{
            Com::{
                StructuredStorage::{IPropertyBag2, PROPBAG2},
                *,
            },
            Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_R4},
        },
        UI::Shell::*,
    },
    core::{HSTRING, Interface, PWSTR},
};

pub fn ext(p: &Path) -> String {
    p.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
#[inline]
fn ext_eq_any(p: &Path, list: &[&str]) -> bool {
    let Some(e) = p.extension().and_then(|s| s.to_str()) else {
        return false;
    };
    list.iter().any(|&x| e.eq_ignore_ascii_case(x))
}
pub fn kind(p: &Path) -> Option<bool> {
    if ext_eq_any(
        p,
        &["jpg", "jpeg", "png", "heic", "heif", "webp", "bmp", "tif", "tiff"],
    ) {
        Some(false)
    } else if ext_eq_any(p, &["mov", "mp4", "m4v", "webm", "avi", "mts", "m2ts"]) {
        Some(true)
    } else {
        None
    }
}
pub fn raw(p: &Path) -> bool {
    ext_eq_any(
        p,
        &["raf", "cr2", "cr3", "crw", "nef", "dng", "arw", "rw2", "orf", "pef"],
    )
}
pub fn serial(path: &Path) -> Result<u32> {
    let root: PathBuf = path.components().take(2).collect();
    let mut sn = 0;
    unsafe {
        GetVolumeInformationW(
            &HSTRING::from(root.as_os_str()),
            None,
            Some(&mut sn),
            None,
            None,
            None,
        )?;
    }
    Ok(sn)
}
pub fn free(dir: &Path) -> Result<u64> {
    let mut free = 0;
    unsafe {
        GetDiskFreeSpaceExW(&HSTRING::from(dir.as_os_str()), Some(&mut free), None, None)?;
    }
    Ok(free)
}
pub fn cards() -> Vec<String> {
    let drives = unsafe { GetLogicalDrives() };
    (3..26).filter(|i|drives & (1<<i)!=0).map(|i|format!("{}:\\", (65+i) as u8 as char))
 .filter(|d|unsafe{GetDriveTypeW(&HSTRING::from(d.as_str()))==2} && Path::new(d).join("DCIM").is_dir()).collect()
}
pub fn stamp(md: &fs::Metadata) -> i64 {
    md.modified()
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|d| d.as_micros() as i64)
        .unwrap_or(0)
}

#[derive(Default, Debug, Clone)]
pub struct Info {
    pub date: String,
    pub estimated: bool,
    pub w: u32,
    pub h: u32,
    pub orient: u32,
    pub duration: u32,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
}
pub fn info(p: &Path, md: &fs::Metadata) -> Info {
    let mut m = Info {
        orient: 1,
        ..Default::default()
    };
    if kind(p) == Some(true) {
        let _ = video_info(p, &mut m);
        if m.w == 0 || m.h == 0 {
            m.w = 1920;
            m.h = 1080;
        }
    } else {
        if let Ok(f) = File::open(p) {
            let mut b = BufReader::with_capacity(65536, f);
            if let Ok(ex) = exif::Reader::new()
                .continue_on_error(true)
                .read_from_container(&mut b)
                .or_else(|e| e.distill_partial_result(|_| {}))
            {
                let value = |tag| ex.get_field(tag, In::PRIMARY).map(|f| &f.value);
                let num = |tag| value(tag).and_then(|v| v.get_uint(0)).unwrap_or(0);
                let string = |tag| match value(tag) {
                    Some(Value::Ascii(v)) => v.first().and_then(|b| std::str::from_utf8(b).ok()),
                    _ => None,
                };
                for tag in [Tag::DateTimeOriginal, Tag::DateTimeDigitized, Tag::DateTime] {
                    if let Some(dt) = string(tag).and_then(|s| {
                        NaiveDateTime::parse_from_str(s.trim(), "%Y:%m:%d %H:%M:%S").ok()
                    }) {
                        m.date = dt.format("%Y-%m-%dT%H:%M:%S").to_string();
                        m.estimated = tag == Tag::DateTime;
                        break;
                    }
                }
                m.orient = num(Tag::Orientation).clamp(1, 8);
                m.w = num(Tag::PixelXDimension);
                m.h = num(Tag::PixelYDimension);
                let gps = |tag, r| {
                    if let Some(Value::Rational(v)) = value(tag)
                        && v.len() >= 3
                    {
                        let f = v[0].to_f64() + v[1].to_f64() / 60. + v[2].to_f64() / 3600.;
                        if f.is_finite() && f <= 180. {
                            return Some(if matches!(string(r), Some("S" | "W")) {
                                -f
                            } else {
                                f
                            });
                        }
                    }
                    None
                };
                m.lat = gps(Tag::GPSLatitude, Tag::GPSLatitudeRef);
                m.lon = gps(Tag::GPSLongitude, Tag::GPSLongitudeRef);
            }
        }
        if (m.w == 0 || m.h == 0)
            && let Ok((w, h)) = image::image_dimensions(p)
        {
            m.w = w;
            m.h = h
        }
        if (5..=8).contains(&m.orient) {
            std::mem::swap(&mut m.w, &mut m.h)
        }
    }
    if m.date.is_empty() {
        let dt: DateTime<Local> = md.modified().unwrap_or(SystemTime::UNIX_EPOCH).into();
        m.date = dt.format("%Y-%m-%dT%H:%M:%S").to_string();
        m.estimated = true;
    }
    m
}

// Skip media payloads, even in multi-gigabyte videos. mvhd and tkhd have fixed prefixes.
fn video_info(path: &Path, m: &mut Info) -> Result<()> {
    fn be(data: &[u8], i: usize) -> u32 {
        u32::from_be_bytes(data[i..i + 4].try_into().unwrap())
    }
    fn atoms(file: &mut File, mut pos: u64, end: u64, depth: u8, m: &mut Info) -> Result<()> {
        for _ in 0..256 {
            if pos.saturating_add(8) > end {
                break;
            }
            file.seek(SeekFrom::Start(pos))?;
            let mut header = [0; 16];
            file.read_exact(&mut header[..8])?;
            let (len, skip) = match be(&header, 0) {
                0 => (end - pos, 8),
                1 => {
                    file.read_exact(&mut header[8..])?;
                    (u64::from_be_bytes(header[8..].try_into()?), 16)
                }
                n => (n as u64, 8),
            };
            ensure!(len >= skip && len <= end - pos, "Invalid video header");
            let next = pos + len;
            match &header[4..8] {
                b"moov" | b"trak" if depth < 2 => atoms(file, pos + skip, next, depth + 1, m)?,
                b"mvhd" if len - skip >= 32 => {
                    let mut a = [0; 32];
                    file.read_exact(&mut a)?;
                    let (epoch, scale, ticks) = if a[0] == 1 {
                        (
                            u64::from_be_bytes(a[4..12].try_into()?),
                            be(&a, 20),
                            u64::from_be_bytes(a[24..32].try_into()?),
                        )
                    } else {
                        (be(&a, 4) as u64, be(&a, 12), be(&a, 16) as u64)
                    };
                    if scale > 0 {
                        m.duration = (ticks as f64 / scale as f64).round() as u32;
                    }
                    if (2082844800..6500000000).contains(&epoch)
                        && let Some(dt) = DateTime::from_timestamp(epoch as i64 - 2082844800, 0)
                    {
                        m.date = dt
                            .with_timezone(&Local)
                            .format("%Y-%m-%dT%H:%M:%S")
                            .to_string();
                    }
                }
                b"tkhd" if len - skip >= 84 => {
                    file.seek(SeekFrom::Start(next - 44))?;
                    let mut a = [0; 44];
                    file.read_exact(&mut a)?;
                    let (w, h) = (be(&a, 36) >> 16, be(&a, 40) >> 16);
                    if w > 0 && h > 0 {
                        (m.w, m.h) = if be(&a, 0) == 0 { (h, w) } else { (w, h) }
                    }
                }
                _ => {}
            }
            pos = next;
        }
        Ok(())
    }
    let mut f = File::open(path)?;
    let end = f.metadata()?.len();
    atoms(&mut f, 0, end, 0, m)
}

pub fn com_init() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

thread_local! {
    static WIC_FACTORY: RefCell<Option<IWICImagingFactory>> = const { RefCell::new(None) };
    static BGR_SCRATCH: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn with_factory<T>(f: impl FnOnce(&IWICImagingFactory) -> Result<T>) -> Result<T> {
    WIC_FACTORY.with(|cell| {
        let factory = {
            let mut slot = cell.borrow_mut();
            if let Some(existing) = slot.as_ref() {
                existing.clone()
            } else {
                com_init();
                let created: IWICImagingFactory = unsafe {
                    CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?
                };
                *slot = Some(created.clone());
                created
            }
        };
        f(&factory)
    })
}

pub fn bitmap(path: &Path, orient: u32, max: u32) -> Result<RgbImage> {
    Ok(decode(path, orient, max, false)?.0)
}

pub fn stack_preview(path: &Path, orient: u32) -> Result<RgbImage> {
    Ok(decode(path, orient, 120, true)?.0)
}

pub fn edit_source(path: &Path, orient: u32) -> Result<(RgbImage, (u32, u32))> {
    decode(path, orient, 2000, false)
}

#[inline]
fn orient_24bpp(src: &[u8], w: u32, h: u32, orient: u32, dst: &mut Vec<u8>) -> (u32, u32) {
    let (wu, hu) = (w as usize, h as usize);
    let len = wu * hu * 3;
    dst.resize(len, 0);
    match orient {
        2 => {
            // Flip horizontal
            let stride = wu * 3;
            for y in 0..hu {
                let srow = &src[y * stride..(y + 1) * stride];
                let drow = &mut dst[y * stride..(y + 1) * stride];
                for x in 0..wu {
                    let si = x * 3;
                    let di = (wu - 1 - x) * 3;
                    drow[di..di + 3].copy_from_slice(&srow[si..si + 3]);
                }
            }
            (w, h)
        }
        3 => {
            // Rotate 180
            for i in 0..wu * hu {
                let si = i * 3;
                let di = (wu * hu - 1 - i) * 3;
                dst[di..di + 3].copy_from_slice(&src[si..si + 3]);
            }
            (w, h)
        }
        4 => {
            // Flip vertical
            let stride = wu * 3;
            for y in 0..hu {
                let srow = &src[y * stride..(y + 1) * stride];
                let drow = &mut dst[(hu - 1 - y) * stride..(hu - y) * stride];
                drow.copy_from_slice(srow);
            }
            (w, h)
        }
        5 => {
            // Transpose: (x, y) -> (y, x), out dims (h, w)
            const BLK: usize = 32;
            let dst_stride = hu * 3;
            let src_stride = wu * 3;
            for by in (0..hu).step_by(BLK) {
                let y_end = (by + BLK).min(hu);
                for bx in (0..wu).step_by(BLK) {
                    let x_end = (bx + BLK).min(wu);
                    for y in by..y_end {
                        let srow = y * src_stride;
                        for x in bx..x_end {
                            let si = srow + x * 3;
                            let di = x * dst_stride + y * 3;
                            dst[di..di + 3].copy_from_slice(&src[si..si + 3]);
                        }
                    }
                }
            }
            (h, w)
        }
        6 => {
            // Rotate 90 CW: (x, y) -> (h - 1 - y, x), out dims (h, w)
            const BLK: usize = 32;
            let dst_stride = hu * 3;
            let src_stride = wu * 3;
            for by in (0..hu).step_by(BLK) {
                let y_end = (by + BLK).min(hu);
                for bx in (0..wu).step_by(BLK) {
                    let x_end = (bx + BLK).min(wu);
                    for y in by..y_end {
                        let srow = y * src_stride;
                        let dx = (hu - 1 - y) * 3;
                        for x in bx..x_end {
                            let si = srow + x * 3;
                            let di = x * dst_stride + dx;
                            dst[di..di + 3].copy_from_slice(&src[si..si + 3]);
                        }
                    }
                }
            }
            (h, w)
        }
        7 => {
            // Transverse: (x, y) -> (h - 1 - y, w - 1 - x), out dims (h, w)
            const BLK: usize = 32;
            let dst_stride = hu * 3;
            let src_stride = wu * 3;
            for by in (0..hu).step_by(BLK) {
                let y_end = (by + BLK).min(hu);
                for bx in (0..wu).step_by(BLK) {
                    let x_end = (bx + BLK).min(wu);
                    for y in by..y_end {
                        let srow = y * src_stride;
                        let dx = (hu - 1 - y) * 3;
                        for x in bx..x_end {
                            let si = srow + x * 3;
                            let di = (wu - 1 - x) * dst_stride + dx;
                            dst[di..di + 3].copy_from_slice(&src[si..si + 3]);
                        }
                    }
                }
            }
            (h, w)
        }
        8 => {
            // Rotate 270 CW: (x, y) -> (y, w - 1 - x), out dims (h, w)
            const BLK: usize = 32;
            let dst_stride = hu * 3;
            let src_stride = wu * 3;
            for by in (0..hu).step_by(BLK) {
                let y_end = (by + BLK).min(hu);
                for bx in (0..wu).step_by(BLK) {
                    let x_end = (bx + BLK).min(wu);
                    for y in by..y_end {
                        let srow = y * src_stride;
                        let dx = y * 3;
                        for x in bx..x_end {
                            let si = srow + x * 3;
                            let di = (wu - 1 - x) * dst_stride + dx;
                            dst[di..di + 3].copy_from_slice(&src[si..si + 3]);
                        }
                    }
                }
            }
            (h, w)
        }
        _ => {
            dst.copy_from_slice(src);
            (w, h)
        }
    }
}

unsafe fn open_scaled_source(
    factory: &IWICImagingFactory,
    path: &Path,
    orient: u32,
    max: u32,
    prefer_thumbnail: bool,
    target_format: &windows::core::GUID,
) -> Result<(IWICBitmapSource, u32, u32, (u32, u32))> {
    unsafe {
        let name = HSTRING::from(path.as_os_str());
        let src: IWICBitmapSource = if kind(path) == Some(true) {
            let item: IShellItemImageFactory = SHCreateItemFromParsingName(&name, None)?;
            let h = item.GetImage(SIZE { cx: 512, cy: 512 }, SIIGBF_THUMBNAILONLY)?;
            let result =
                factory.CreateBitmapFromHBITMAP(h, HPALETTE::default(), WICBitmapIgnoreAlpha);
            let _ = DeleteObject(h.into());
            result?.cast()?
        } else {
            let decoder = factory.CreateDecoderFromFilename(
                &name,
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )?;
            let frame = decoder.GetFrame(0)?;
            if prefer_thumbnail {
                frame
                    .GetThumbnail()
                    .or_else(|_| decoder.GetThumbnail())
                    .or_else(|_| frame.cast())?
            } else {
                frame.cast()?
            }
        };
        let (mut w, mut h) = (0, 0);
        src.GetSize(&mut w, &mut h)?;
        ensure!(
            w > 0 && h > 0 && w as u64 * h as u64 <= 200_000_000,
            "Image exceeds decoder limits"
        );
        let dimensions = if (5..=8).contains(&orient) {
            (h, w)
        } else {
            (w, h)
        };
        let factor = (max as f64 / w.max(h) as f64).min(1.);
        // Attach scaler directly to the decoder frame so WIC uses native DCT scaling
        // internally in a single streaming pass without extra intermediate copies.
        let scaled: IWICBitmapSource = if factor < 1. {
            w = ((w as f64 * factor).round() as u32).max(1);
            h = ((h as f64 * factor).round() as u32).max(1);
            let s = factory.CreateBitmapScaler()?;
            s.Initialize(&src, w, h, WICBitmapInterpolationModeFant)?;
            s.cast()?
        } else {
            src
        };
        let ready = if scaled.GetPixelFormat().ok().as_ref() == Some(target_format) {
            scaled
        } else {
            let convert = factory.CreateFormatConverter()?;
            convert.Initialize(
                &scaled,
                target_format,
                WICBitmapDitherTypeNone,
                None,
                0.,
                WICBitmapPaletteTypeCustom,
            )?;
            convert.cast()?
        };
        Ok((ready, w, h, dimensions))
    }
}

fn decode(
    path: &Path,
    orient: u32,
    max: u32,
    prefer_thumbnail: bool,
) -> Result<(RgbImage, (u32, u32))> {
    with_factory(|factory| unsafe {
        let (src, w, h, dimensions) = open_scaled_source(
            factory,
            path,
            orient,
            max,
            prefer_thumbnail,
            &GUID_WICPixelFormat24bppRGB,
        )?;
        let mut raw = vec![0u8; w as usize * h as usize * 3];
        src.CopyPixels(std::ptr::null(), w * 3, &mut raw)?;
        let (fw, fh, final_raw) = if (2..=8).contains(&orient) {
            let mut rotated = Vec::new();
            let (rw, rh) = orient_24bpp(&raw, w, h, orient, &mut rotated);
            (rw, rh, rotated)
        } else {
            (w, h, raw)
        };
        Ok((RgbImage::from_raw(fw, fh, final_raw).unwrap(), dimensions))
    })
}

unsafe fn wic_encode_bgr_jpeg(
    factory: &IWICImagingFactory,
    bgr: &[u8],
    w: u32,
    h: u32,
    q: u8,
) -> Result<Vec<u8>> {
    unsafe {
        let stream = SHCreateMemStream(None).context("Could not create WIC memory stream")?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame: Option<IWICBitmapFrameEncode> = None;
        let mut bag: Option<IPropertyBag2> = None;
        encoder.CreateNewFrame(&mut frame, &mut bag)?;
        let frame = frame.context("Missing WIC JPEG frame encoder")?;
        if let Some(bag) = bag.as_ref() {
            let mut name: Vec<u16> = "ImageQuality\0".encode_utf16().collect();
            let prop = PROPBAG2 {
                pstrName: PWSTR(name.as_mut_ptr()),
                ..Default::default()
            };
            let val = VARIANT {
                Anonymous: VARIANT_0 {
                    Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                        vt: VT_R4,
                        wReserved1: 0,
                        wReserved2: 0,
                        wReserved3: 0,
                        Anonymous: VARIANT_0_0_0 {
                            fltVal: (q as f32 / 100.0).clamp(0.01, 1.0),
                        },
                    }),
                },
            };
            let _ = bag.Write(1, &prop, &val);
        }
        frame.Initialize(bag.as_ref())?;
        frame.SetSize(w, h)?;
        let mut format = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut format)?;
        ensure!(format == GUID_WICPixelFormat24bppBGR, "Unexpected JPEG format");
        frame.WritePixels(h, w * 3, bgr)?;
        frame.Commit()?;
        encoder.Commit()?;
        drop(frame);
        drop(bag);
        drop(encoder);
        let mut end_pos = 0u64;
        stream.Seek(0, STREAM_SEEK_END, Some(&mut end_pos))?;
        let len = usize::try_from(end_pos).context("Encoded JPEG exceeds addressable memory")?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut out = vec![0u8; len];
        let mut read_total = 0usize;
        while read_total < len {
            let chunk = u32::try_from(len - read_total).unwrap_or(u32::MAX);
            let mut read = 0u32;
            stream
                .Read(
                    out[read_total..].as_mut_ptr().cast(),
                    chunk,
                    Some(&mut read),
                )
                .ok()?;
            if read == 0 {
                break;
            }
            read_total += read as usize;
        }
        ensure!(read_total == len, "Incomplete WIC stream read");
        Ok(out)
    }
}

/// Fast direct WIC decode -> Fant scale -> cache-blocked orient -> SIMD JPEG encode
/// directly in 24bppBGR without intermediate RgbImage allocation or RGB/BGR swizzling.
pub fn preview_jpeg(path: &Path, orient: u32, max: u32, q: u8) -> Result<Vec<u8>> {
    with_factory(|factory| unsafe {
        let (src, w, h, _) = open_scaled_source(
            factory,
            path,
            orient,
            max,
            false,
            &GUID_WICPixelFormat24bppBGR,
        )?;
        BGR_SCRATCH.with(|cell| {
            let mut bgr = cell.borrow_mut();
            let needed = w as usize * h as usize * 3;
            bgr.resize(needed, 0);
            src.CopyPixels(std::ptr::null(), w * 3, &mut bgr[..needed])?;
            let out = if (2..=8).contains(&orient) {
                let mut rotated = Vec::new();
                let (fw, fh) = orient_24bpp(&bgr[..needed], w, h, orient, &mut rotated);
                wic_encode_bgr_jpeg(factory, &rotated, fw, fh, q)?
            } else {
                wic_encode_bgr_jpeg(factory, &bgr[..needed], w, h, q)?
            };
            if bgr.capacity() > 8 * 1024 * 1024 {
                bgr.truncate(0);
                bgr.shrink_to_fit();
            }
            Ok(out)
        })
    })
}

fn jpeg_fallback(img: &RgbImage, q: u8) -> Result<Vec<u8>> {
    let mut data = vec![];
    JpegEncoder::new_with_quality(&mut data, q)
        .write_image(
            img,
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgb8,
        )
        .context("JPEG encoding failed")?;
    Ok(data)
}

pub fn jpeg(img: &RgbImage, q: u8) -> Result<Vec<u8>> {
    let (w, h) = img.dimensions();
    let byte_len = img.as_raw().len();
    if w > 0 && h > 0 && byte_len <= 48 * 1024 * 1024 {
        let wic_res = with_factory(|factory| unsafe {
            BGR_SCRATCH.with(|cell| {
                let mut bgr = cell.borrow_mut();
                bgr.resize(byte_len, 0);
                for (src, dst) in img
                    .as_raw()
                    .chunks_exact(3)
                    .zip(bgr.chunks_exact_mut(3))
                {
                    dst[0] = src[2];
                    dst[1] = src[1];
                    dst[2] = src[0];
                }
                let out = wic_encode_bgr_jpeg(factory, &bgr[..byte_len], w, h, q)?;
                if bgr.capacity() > 8 * 1024 * 1024 {
                    bgr.truncate(0);
                    bgr.shrink_to_fit();
                }
                Ok(out)
            })
        });
        if let Ok(data) = wic_res {
            return Ok(data);
        }
    }
    jpeg_fallback(img, q)
}
