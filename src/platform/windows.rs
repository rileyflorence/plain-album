use crate::media;
use anyhow::{Context, Result, ensure};
use image::RgbImage;
use std::{
    cell::RefCell,
    fs,
    mem::ManuallyDrop,
    path::{Path, PathBuf},
    process::Command,
};
use tao::{
    dpi::PhysicalSize,
    platform::windows::{IconExtWindows, WindowBuilderExtWindows},
    window::{Icon, Window, WindowBuilder},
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
use wry::{WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows};

pub fn default_data_dir() -> PathBuf {
    let legacy = PathBuf::from(r"D:\Codex\PhotoApp\Library");
    if legacy.join("Library.sqlite").is_file() {
        return legacy;
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|s| !s.is_empty()) {
        PathBuf::from(local).join("PlainAlbum")
    } else if let Some(home) = std::env::var_os("USERPROFILE").filter(|s| !s.is_empty()) {
        PathBuf::from(home).join("AppData").join("Local").join("PlainAlbum")
    } else {
        PathBuf::from("PlainAlbum")
    }
}

pub fn default_sources() -> &'static [(&'static str, bool)] {
    &[]
}

pub fn thread_init() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

pub fn is_regular_entry(md: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    md.file_attributes() & 0x400 == 0
}

pub fn volume_serial(path: &Path) -> Result<u32> {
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

pub fn free_space(dir: &Path) -> Result<u64> {
    let mut free = 0;
    unsafe {
        GetDiskFreeSpaceExW(
            &HSTRING::from(dir.as_os_str()),
            Some(&mut free),
            None,
            None,
        )?;
    }
    Ok(free)
}

pub fn camera_cards() -> Vec<String> {
    let drives = unsafe { GetLogicalDrives() };
    (3..26)
        .filter(|i| drives & (1 << i) != 0)
        .map(|i| format!("{}:\\", (65 + i) as u8 as char))
        .filter(|d| {
            (unsafe { GetDriveTypeW(&HSTRING::from(d.as_str())) == 2 })
                && Path::new(d).join("DCIM").is_dir()
        })
        .collect()
}

/// Moves `from` to `to` without replacing an existing file.
/// Returns `Ok(false)` when `to` already exists.
pub fn move_no_replace(from: &Path, to: &Path) -> Result<bool> {
    let r = unsafe {
        MoveFileW(
            &HSTRING::from(from.as_os_str()),
            &HSTRING::from(to.as_os_str()),
        )
    };
    match r {
        Ok(()) => Ok(true),
        Err(_) if to.exists() => Ok(false),
        Err(e) => Err(e.into()),
    }
}

pub fn reveal_in_file_manager(path: &Path) -> Result<()> {
    Command::new("explorer.exe")
        .arg("/select,")
        .arg(path)
        .spawn()?;
    Ok(())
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
                thread_init();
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
        let src: IWICBitmapSource = if media::kind(path) == Some(true) {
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

pub fn decode(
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
            let (rw, rh) = media::orient_24bpp(&raw, w, h, orient, &mut rotated);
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
                let (fw, fh) = media::orient_24bpp(&bgr[..needed], w, h, orient, &mut rotated);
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

pub fn encode_jpeg(img: &RgbImage, q: u8) -> Result<Vec<u8>> {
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
    media::jpeg_fallback(img, q)
}

pub fn configure_window(builder: WindowBuilder, second: bool) -> WindowBuilder {
    // Load the two window sizes from the same multi-resolution icon as Explorer.
    let icon = |size| Icon::from_resource(1, Some(PhysicalSize::new(size, size))).ok();
    builder
        .with_window_icon(icon(16))
        .with_taskbar_icon(icon(256))
        .with_maximized(!second)
}

pub fn web_context(home: &Path, _second: bool) -> WebContext {
    WebContext::new(Some(home.join("Interface")))
}

pub fn build_webview(builder: WebViewBuilder<'_>, window: &Window) -> Result<WebView> {
    Ok(builder
        .with_default_context_menus(false)
        .with_browser_accelerator_keys(false)
        .build(window)?)
}

pub fn system_theme() -> Option<crate::platform::SystemTheme> {
    None
}

pub fn watch_system_theme(
    _on_change: impl Fn(Option<crate::platform::SystemTheme>) + Send + 'static,
) {
}
