//! Run with cargo run --locked --release --example photo_bench.
//! The desktop app can stay open. Only a private copy of the database is writable.
#![allow(dead_code)]
#[path = "../src/api.rs"]
mod api;
#[path = "../src/catalog.rs"]
mod catalog;
#[path = "../src/edits.rs"]
mod edits;
#[path = "../src/grading.rs"]
mod grading;
#[path = "../src/media.rs"]
mod media;
#[path = "../src/platform/mod.rs"]
mod platform;
#[path = "../src/stacks.rs"]
mod stacks;
#[path = "../src/transfer.rs"]
mod transfer;

use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags};
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};
use tao::{
    event::Event,
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::run_return::EventLoopExtRunReturn,
    window::WindowBuilder,
};
use wry::{WebContext, WebViewBuilder, http::Response};

fn main() -> Result<()> {
    const N: usize = 48;
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let home = std::env::var_os("PLAIN_ALBUM_DATA")
        .or_else(|| std::env::var_os("FAMILY_PHOTOS_DATA"))
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("Library"));
    let work = root.join(".dev");
    fs::create_dir_all(&work)?;
    let session = tempfile::tempdir_in(&work)?;
    let snapshot = session.path().join("Library.sqlite");
    let source = Connection::open_with_flags(
        home.join("Library.sqlite"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    source.backup("main", &snapshot, Some(|_| {}))?;
    drop(source);
    let cat = catalog::Catalog::open(session.path().to_path_buf(), false)?;
    let db = cat.db()?;
    let counts: (i64, i64, i64) =
        db.query_row("SELECT count(*),sum(kind),sum(bytes) FROM media", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?;
    let population = db.prepare("SELECT id,w*h,bytes FROM media WHERE kind=0 AND status='' AND w>0 AND h>0 AND lower(path) GLOB '*.jp*g' ORDER BY coalesce(custom,date),id")?
        .query_map([], |r| Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    ensure!(population.len() > N, "Requires at least 49 JPEGs");
    let sample: Vec<_> = (0..N)
        .map(|i| population[(2 * i + 1) * population.len() / (2 * N)])
        .collect();
    let ids: Vec<_> = sample.iter().map(|v| v.0).collect();
    let sizes: Vec<_> = sample.iter().map(|v| [v.1, v.2]).collect();
    for &id in &ids {
        catalog::Catalog::item(&db, id)?.verify()?;
    }
    let mut catalog_ms = Vec::new();
    for _ in 0..15 {
        let start = Instant::now();
        let lib = cat.library()?;
        catalog_ms.push(start.elapsed().as_secs_f64() * 1000.);
        ensure!(lib["items"].as_array().unwrap().len() == counts.0 as usize);
    }
    let start = Instant::now();
    let scan = cat.scan()?;
    let scan_ms = start.elapsed().as_secs_f64() * 1000.;
    println!("{scan} in {scan_ms:.1} ms. Testing {N} JPEGs.");
    let html =
        include_str!("photo_bench.html").replace("SAMPLE_IDS", &serde_json::to_string(&ids)?);
    let mut events = EventLoopBuilder::<String>::with_user_event().build();
    let proxy = events.create_proxy();
    let window = WindowBuilder::new()
        .with_visible(false)
        .with_title("Plain Album · Benchmark")
        .build(&events)?;
    let mut ctx = WebContext::new(Some(work.join("BenchInterface")));
    let workers = api::Workers::new(&cat);
    let view_builder = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_asynchronous_custom_protocol("photos".into(), move |_, request, response| {
            match request.uri().path() {
                "/bench" => response.respond(
                    Response::builder()
                        .header("Content-Type", "text/html; charset=utf-8")
                        .header("Cache-Control", "no-store")
                        .body(html.clone().into_bytes())
                        .unwrap(),
                ),
                path if path.starts_with("/thumb/")
                    || path.starts_with("/screen/")
                    || path.starts_with("/full/") =>
                {
                    workers.submit(request, response)
                }
                _ => response.respond(
                    Response::builder()
                        .status(404)
                        .body(Vec::<u8>::new())
                        .unwrap(),
                ),
            }
        })
        .with_ipc_handler(move |msg| {
            let _ = proxy.send_event(msg.into_body());
        })
        .with_url("photos://localhost/bench");
    let _view = platform::build_webview(view_builder, &window)?;
    let stop = Instant::now() + Duration::from_secs(240);
    let mut result = None;
    events.run_return(|event, _, flow| {
        *flow = ControlFlow::WaitUntil(stop);
        if Instant::now() >= stop {
            *flow = ControlFlow::Exit;
            return;
        }
        if let Event::UserEvent(msg) = event {
            if msg.starts_with("stage ") {
                println!("{msg}");
                return;
            }
            result = Some(msg);
            *flow = ControlFlow::Exit;
        }
    });
    let render: Value = serde_json::from_str(&result.context("Benchmark timed out")?)?;
    ensure!(render.get("error").is_none(), "Render failed: {render}");
    for &id in &ids {
        let item = catalog::Catalog::item(&db, id)?;
        ensure!(
            item.cache(&cat, 520).is_file() && item.cache(&cat, 2000).is_file(),
            "Preview missing"
        );
    }
    let report = json!({"files":counts.0,"videos":counts.1,"bytes":counts.2,"population":population.len(),
                      "sizes":sizes,"catalog_ms":catalog_ms,"rescan_ms":scan_ms,"render":render});
    fs::write(
        work.join("photo-bench.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    println!("Completed. Aggregate input sizes and timing samples saved under .dev.");
    Ok(())
}
