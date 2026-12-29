#![cfg_attr(windows, windows_subsystem = "windows")]
mod api;
mod catalog;
mod edits;
mod grading;
mod media;
mod platform;
mod stacks;
#[cfg(test)]
mod tests;
mod transfer;
use anyhow::Result;
use std::{path::PathBuf, time::Instant};
static MEASURE: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
fn launch() -> Result<()> {
    if std::env::args().any(|s| s == "--measure") {
        let _ = MEASURE.set(Instant::now());
    }
    let dir = std::env::var_os("PLAIN_ALBUM_DATA")
        .or_else(|| std::env::var_os("FAMILY_PHOTOS_DATA"));
    let cat = catalog::Catalog::open(
        dir.clone()
            .map(PathBuf::from)
            .unwrap_or_else(platform::default_data_dir),
        dir.is_none(),
    )?;
    if std::env::args().any(|s| s == "--warm") {
        media::com_init();
        let start = Instant::now();
        let ids=cat.db()?.prepare("SELECT id FROM media WHERE kind=0 AND status='' ORDER BY coalesce(custom,date) DESC,id DESC LIMIT 80")?.query_map([],|r|r.get::<_,i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut stats = String::new();
        for pass in ["first", "cached"] {
            let timer = Instant::now();
            let mut ok = 0;
            for id in &ids {
                let req = wry::http::Request::builder()
                    .uri(format!("/thumb/{id}"))
                    .body(Vec::new())?;
                if api::handle(&cat, req).is_ok() {
                    ok += 1;
                }
            }
            stats.push_str(&format!(
                "{pass} pass: {ok}/{} previews in {:?}.\n",
                ids.len(),
                timer.elapsed()
            ));
        }
        stats.push_str(&format!("Total {:?}", start.elapsed()));
        std::fs::write(cat.home.join("Warm.txt"), stats)?;
        return Ok(());
    }
    if std::env::args().any(|s| s == "--index") {
        media::com_init();
        let start = Instant::now();
        let result = cat.scan()?;
        let scan = start.elapsed();
        let data = cat.library()?;
        let stat = format!(
            "{result} in {scan:?}. Loaded {} items in {:?}.",
            data["items"].as_array().unwrap().len(),
            start.elapsed() - scan
        );
        std::fs::write(cat.home.join("Index.txt"), stat)?;
        return Ok(());
    }
    desktop(cat)
}

use std::sync::Arc;
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget},
    window::{Fullscreen, ResizeDirection, Window, WindowBuilder},
};
use wry::{WebContext, WebView, WebViewBuilder};
type Message = (bool, String);
fn main() {
    if let Err(e) = launch() {
        eprintln!("Plain Album error: {e:#}");
        rfd::MessageDialog::new()
            .set_title("Plain Album")
            .set_description(format!("{e:#}"))
            .set_level(rfd::MessageLevel::Error)
            .show();
    }
}
struct Frame {
    view: WebView,
    window: Window,
    _context: WebContext,
}
fn frame(
    target: &EventLoopWindowTarget<Message>,
    proxy: EventLoopProxy<Message>,
    workers: api::Workers,
    cat: &catalog::Shared,
    parent: Option<&Window>,
) -> Result<Frame> {
    let second = parent.is_some();
    let builder = WindowBuilder::new()
        .with_title(if second {
            "Plain Album · Preview"
        } else {
            "Plain Album"
        })
        .with_decorations(false)
        .with_inner_size(LogicalSize::new(1300, 820))
        .with_min_inner_size(LogicalSize::new(760, 500));
    let mut builder = platform::configure_window(builder, second);
    if let Some(main) = parent
        && let Some(other) = main
            .available_monitors()
            .find(|m| Some(m) != main.current_monitor().as_ref())
    {
        builder = builder
            .with_position(other.position())
            .with_fullscreen(Some(Fullscreen::Borderless(Some(other))));
    }
    let window = builder.build(target)?;
    let mut ctx = platform::web_context(&cat.home, second);
    let view_builder = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_asynchronous_custom_protocol("photos".into(), move |_, q, r| workers.submit(q, r))
        .with_ipc_handler(move |msg| {
            let _ = proxy.send_event((second, msg.into_body()));
        })
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_navigation_handler(|s| {
            s.starts_with("http://photos.localhost/") || s.starts_with("photos://localhost/")
        })
        .with_devtools(false)
        .with_autoplay(true)
        .with_background_color((252, 250, 246, 255))
        .with_url(if second {
            "photos://localhost/second"
        } else {
            "photos://localhost/"
        });
    let view = platform::build_webview(view_builder, &window)?;
    Ok(Frame {
        view,
        window,
        _context: ctx,
    })
}
fn desktop(cat: catalog::Shared) -> Result<()> {
    let _lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(cat.home.join("open.lock"))?;
    _lock
        .try_lock()
        .map_err(|_| anyhow::anyhow!("Plain Album is already running."))?;
    let event_loop = EventLoopBuilder::<Message>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    // Pre-warm the serialized library JSON and first viewport thumbnails in RAM
    // concurrently while WebView2 initializes.
    let prewarm_cat = Arc::clone(&cat);
    std::thread::spawn(move || prewarm_cat.prewarm_startup());
    let workers = api::Workers::new(&cat);
    let main = frame(&event_loop, proxy.clone(), workers.clone(), &cat, None)?;
    let mut preview: Option<Frame> = None;
    let mut viewer_fullscreen = false;
    let mut editing = false;
    let mut timings = String::new();
    let scan_started = Arc::new(std::sync::atomic::AtomicBool::new(false));
    {
        let theme_cat = Arc::clone(&cat);
        let theme_proxy = proxy.clone();
        platform::watch_system_theme(move |_| {
            theme_cat.invalidate_library();
            let _ = theme_proxy.send_event((false, "theme-changed".to_owned()));
        });
    }
    let copy = Arc::clone(&cat);
    std::thread::spawn(move || {
        media::com_init();
        if let Err(e) = api::prepare_previews(&copy) {
            eprintln!("Preview preparation paused: {e:#}");
        }
    });
    // Start the initial background scan once the first screen of thumbnails is painted
    // (or after a short fallback delay for empty/tiny libraries) so startup I/O is uncontended.
    {
        let scan_cat = Arc::clone(&cat);
        let started = Arc::clone(&scan_started);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1600));
            if !started.swap(true, std::sync::atomic::Ordering::SeqCst) {
                let _ = scan_cat.run("Checking originals", |c| c.scan());
            }
        });
    }
    event_loop.run(move |evt, target, flow| {
        let _keep = &_lock;
        *flow = ControlFlow::Wait;
        let (second, cmd) = match evt {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                window_id,
                ..
            } => (window_id != main.window.id(), "close".to_owned()),
            Event::UserEvent(message) => message,
            _ => return,
        };
        let win = if second {
            let Some(ref other) = preview else { return };
            &other.window
        } else {
            &main.window
        };
        match cmd.as_str() {
            "close" if second => {
                preview = None;
                let _ = main.view.evaluate_script("window.previewClosed?.()");
            }
            "editing" if !second => editing = true,
            "editing-done" if !second => editing = false,
            "close" if editing => {
                let _ = main.view.evaluate_script("window.cancelEdit?.()");
            }
            "close" => {
                let copying = {
                    let s = cat.progress.lock().unwrap();
                    s.busy
                        && matches!(
                            s.label.as_str(),
                            "Copying and verifying" | "Exporting copies"
                        )
                };
                if copying || cat.io.try_lock().is_err() {
                    let _ = main.view.evaluate_script("window.waitForCopy?.()");
                } else {
                    *flow = ControlFlow::Exit;
                }
            }
            "theme-changed" if !second => {
                let json = serde_json::to_string(&platform::system_theme())
                    .unwrap_or_else(|_| "null".into());
                let script = format!("window.applySystemTheme?.({json})");
                let _ = main.view.evaluate_script(&script);
                if let Some(ref other) = preview {
                    let _ = other.view.evaluate_script(&script);
                }
            }
            "first-thumbnail" | "ten-thumbnails" if !second => {
                if let Some(start) = MEASURE.get() {
                    timings.push_str(&format!("{cmd} {} ms\n", start.elapsed().as_millis()));
                    let _ = std::fs::write(cat.home.join("Startup.txt"), &timings);
                }
                if cmd == "ten-thumbnails"
                    && !scan_started.swap(true, std::sync::atomic::Ordering::SeqCst)
                {
                    let _ = cat.run("Checking originals", |c| c.scan());
                }
            }
            "min" => win.set_minimized(true),
            "max" => {
                if win.fullscreen().is_some() {
                    if !second {
                        viewer_fullscreen = false;
                    }
                    win.set_fullscreen(None)
                } else {
                    win.set_maximized(!win.is_maximized())
                }
            }
            "drag" => {
                let _ = win.drag_window();
            }
            "fullscreen" | "viewer-fullscreen" => {
                let entering = win.fullscreen().is_none();
                if !second {
                    viewer_fullscreen = entering && cmd == "viewer-fullscreen";
                }
                win.set_fullscreen(entering.then_some(Fullscreen::Borderless(None)));
            }
            // Preserve full screen if the grid was already using it.
            "viewer-closed" if !second && viewer_fullscreen => {
                viewer_fullscreen = false;
                win.set_fullscreen(None);
            }
            "second" if !second => {
                if preview.is_some() {
                    preview = None;
                    let _ = main.view.evaluate_script("window.previewClosed?.()");
                } else {
                    match frame(
                        target,
                        proxy.clone(),
                        workers.clone(),
                        &cat,
                        Some(&main.window),
                    ) {
                        Ok(w) => {
                            preview = Some(w);
                            main.window.set_focus();
                        }
                        Err(_) => {
                            let _ = main.view.evaluate_script("window.previewClosed?.(true)");
                        }
                    }
                }
            }
            s if s.starts_with("resize:") => {
                use ResizeDirection::*;
                let d = match &s[7..] {
                    "n" => North,
                    "s" => South,
                    "e" => East,
                    "w" => West,
                    "nw" => NorthWest,
                    "ne" => NorthEast,
                    "sw" => SouthWest,
                    _ => SouthEast,
                };
                if !win.is_maximized() {
                    let _ = win.drag_resize_window(d);
                }
            }
            s if s.starts_with("sync:") => {
                if let Some(view) = if second {
                    Some(&main)
                } else {
                    preview.as_ref()
                } {
                    let message = serde_json::to_string(&s[5..]).unwrap();
                    let _ = view
                        .view
                        .evaluate_script(&format!("window.receive?.({message})"));
                }
            }
            _ => {}
        }
    })
}
