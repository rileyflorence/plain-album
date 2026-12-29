use super::{
    api::{api, handle},
    catalog::{Catalog, Shared},
    media, transfer,
};
use anyhow::Result;
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
};
use tempfile::TempDir;
use wry::http::Request;

#[cfg(windows)]
#[test]
fn windows_icons_load_at_shell_sizes() {
    use tao::{dpi::PhysicalSize, platform::windows::IconExtWindows, window::Icon};
    for size in [16, 20, 24, 28, 32, 40, 48, 64, 96, 128, 256] {
        Icon::from_resource(1, Some(PhysicalSize::new(size, size))).unwrap();
    }
}

fn setup() -> Result<(TempDir, Shared, PathBuf, PathBuf)> {
    media::com_init();
    let temp = tempfile::tempdir()?;
    let dest = temp.path().join("dest");
    let card = temp.path().join("card");
    fs::create_dir(&dest)?;
    fs::create_dir(&card)?;
    let c = Catalog::open(temp.path().join("db"), false)?;
    c.add_source(&dest, true)?;
    Ok((temp, c, dest, card))
}
fn sample(path: &Path, color: u8) -> Result<()> {
    image::RgbImage::from_pixel(91, 53, image::Rgb([color, 127, 89])).save(path)?;
    Ok(())
}
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut found = vec![];
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            found.extend(files(&p))
        } else {
            found.push(p)
        }
    }
    found
}
fn first(c: &Shared) -> i64 {
    c.library().unwrap()["items"][0][0].as_i64().unwrap()
}

#[test]
fn editing_keeps_originals_and_exports_adjusted_copies() -> Result<()> {
    let (temp, c, dest, _) = setup()?;
    let photo = dest.join("still.png");
    image::RgbImage::from_fn(2400, 1200, |x, y| {
        image::Rgb([(x / 12) as u8, (y / 6) as u8, 90])
    })
    .save(&photo)?;
    let original = fs::read(&photo)?;
    c.scan()?;
    let id = first(&c);
    let item = Catalog::item(&c.db()?, id)?;
    let start = || api(&c, json!({"action":"beginEdit","id":id,"stamp":item.stamp}));
    let begin = start()?;
    let preview = |path: &str| -> Result<Vec<u8>> {
        Ok(handle(
            &c,
            Request::builder()
                .uri(format!("/{path}/{id}"))
                .body(vec![])?,
        )?
        .into_body())
    };
    let thumb = preview("thumb")?;
    let recipe = json!({"turns":1,"crop":[0.0,0.0,0.5,1.0],"exposure":25,"mono":true});
    let draft = handle(
        &c,
        Request::builder()
            .method("POST")
            .uri(format!("/adjust/{}", begin["token"]))
            .body(serde_json::to_vec(&json!({"edit":recipe,"quick":true}))?)?,
    )?;
    assert_eq!(
        image::load_from_memory(draft.body())?
            .to_rgb8()
            .dimensions(),
        (210, 840)
    );
    assert_eq!(preview("thumb")?, thumb);
    assert!(c.library()?["edits"].as_object().unwrap().is_empty());
    let saved = api(
        &c,
        json!({"action":"saveEdit","token":begin["token"],"edit":recipe}),
    )?;
    assert_eq!(saved["aspect"], 0.25);
    assert_ne!(preview("thumb")?, thumb);
    assert_eq!(
        image::load_from_memory(&preview("screen")?)?
            .to_rgb8()
            .dimensions(),
        (500, 2000)
    );
    assert_eq!(
        image::load_from_memory(&preview("full")?)?
            .to_rgb8()
            .dimensions(),
        (600, 2400)
    );
    let reopened = Catalog::open(c.home.clone(), false)?;
    assert_eq!(reopened.library()?["edits"][id.to_string()], saved);
    let snap = rusqlite::Connection::open(c.snapshot()?)?;
    assert!(Catalog::item(&snap, id)?.edit.is_some());
    for (name, mode) in [
        ("original", transfer::Export::Original),
        ("edited", transfer::Export::Edited),
        ("book", transfer::Export::Book),
    ] {
        let folder = temp.path().join(name);
        fs::create_dir(&folder)?;
        transfer::export(&c, folder.clone(), &[id], mode)?;
        let exported = files(&folder);
        assert_eq!(exported.len(), 1);
        let bytes = fs::read(&exported[0])?;
        if mode == transfer::Export::Original {
            assert_eq!(bytes, original)
        } else {
            let img = image::load_from_memory(&bytes)?.into_rgb8();
            assert_eq!(img.dimensions(), (600, 2400));
            let [r, g, b] = img.get_pixel(100, 600).0;
            assert!(r.abs_diff(g) <= 2 && b.abs_diff(g) <= 2);
        }
    }
    let next = start()?;
    assert_eq!(next["edit"]["mono"], true);
    api(
        &c,
        json!({"action":"saveEdit","token":next["token"],"edit":next["base"]}),
    )?;
    assert_eq!(preview("thumb")?, thumb);
    assert_eq!(fs::read(&photo)?, original);
    assert_eq!(files(&dest).len(), 1);
    Ok(())
}

#[test]
fn edits_reject_invalid_or_replaced_sources_and_cancel_cleanly() -> Result<()> {
    let (_temp, c, dest, _) = setup()?;
    let photo = dest.join("original.png");
    sample(&photo, 60)?;
    c.scan()?;
    let id = first(&c);
    let item = Catalog::item(&c.db()?, id)?;
    let begin = || api(&c, json!({"action":"beginEdit","id":id,"stamp":item.stamp}));
    let session = begin()?;
    let token = &session["token"];
    for recipe in [
        json!({"crop":[0.7,0.0,0.8,1.0]}),
        json!({"angle":800}),
        json!({"exposure":510}),
        json!({"turns":4}),
    ] {
        assert!(api(&c, json!({"action":"saveEdit","token":token,"edit":recipe})).is_err());
    }
    api(&c, json!({"action":"endEdit","token":token}))?;
    assert!(
        api(
            &c,
            json!({"action":"saveEdit","token":token,"edit":{"flip":true}})
        )
        .is_err()
    );
    let next = begin()?;
    fs::write(&photo, b"now different")?;
    assert!(
        api(
            &c,
            json!({"action":"saveEdit","token":next["token"],"edit":{"mono":true}})
        )
        .is_err()
    );
    assert!(c.library()?["edits"].as_object().unwrap().is_empty());
    Ok(())
}
#[test]
fn retouch_geometry_color_and_auto_enhance() -> Result<()> {
    use super::edits::Edit;
    let img = image::RgbImage::from_fn(80, 60, |x, y| {
        image::Rgb([100 + x as u8, 100 + y as u8, 90])
    });
    assert_eq!(Edit::default().apply(img.clone()), img);
    let rotate = Edit::parse(r#"{"turns":1,"flip":true}"#)?.apply(img.clone());
    assert_eq!(rotate.dimensions(), (60, 80));
    assert_eq!(rotate.get_pixel(10, 20), img.get_pixel(20, 10));
    let straighten = Edit::parse(r#"{"angle":80,"sharpness":40}"#)?.apply(img.clone());
    assert!(straighten.width() < 80 && straighten.height() < 60);
    assert!(straighten.pixels().all(|p| p[0] > 0 && p[1] > 0));
    let bright = Edit::parse(r#"{"exposure":100}"#)?.apply(img.clone());
    assert!(bright.get_pixel(1, 1)[0] > img.get_pixel(1, 1)[0]);
    let (_temp, c, dest, _) = setup()?;
    let dark = dest.join("dark.png");
    image::RgbImage::from_pixel(48, 24, image::Rgb([20, 20, 20])).save(&dark)?;
    c.scan()?;
    let item = Catalog::item(&c.db()?, first(&c))?;
    let data = super::edits::begin(&c, item.id, item.stamp)?;
    assert!(data["auto"]["exposure"].as_i64().unwrap() > 0);
    Edit::parse(&data["auto"].to_string())?;
    Ok(())
}

#[test]
fn similar_bursts_are_visual_reversible_and_cached() -> Result<()> {
    let (_tmp, c, dest, _) = setup()?;
    // A small difference in framing and exposure is expected within a burst.
    for n in 0..5 {
        let shot = image::RgbImage::from_fn(160, 100, |x, y| {
            let xx = if n == 2 { 159 - x } else { x };
            if xx + y / 2 < 95 + n {
                image::Rgb([40 + n as u8, 80, 140])
            } else {
                image::Rgb([240, 170, 30 + n as u8])
            }
        });
        shot.save(dest.join(format!("{n}.jpg")))?;
    }
    c.scan()?;
    let db = c.db()?;
    let mut ids = vec![];
    for n in 0..5 {
        let path = dest.join(format!("{n}.jpg"));
        let id: i64 = db.query_row(
            "SELECT id FROM media WHERE path=?",
            [path.to_string_lossy()],
            |r| r.get(0),
        )?;
        ids.push(id);
        api(
            &c,
            json!({"action":"date","id":id,"value":format!("2025-06-05T08:00:0{n}")}),
        )?;
    }
    api(&c, json!({"action":"favorite","id":ids[0],"on":true}))?;
    let album = api(&c, json!({"action":"album","name":"Keep both"}))?;
    api(
        &c,
        json!({"action":"membership","id":album,"ids":ids[..2].to_vec(),"on":true}),
    )?;
    let before = c.library()?;
    let plan = api(&c, json!({"action":"stackPlan"}))?;
    let analyzed = api(&c, json!({"action":"stackBatch","runs":plan["pending"]}))?;
    let expected = json!([[ids[4], ids[3]], [ids[1], ids[0]]]);
    assert_eq!(analyzed["groups"], expected);
    assert_eq!(analyzed["skipped"], 0);
    let cached = api(&c, json!({"action":"stackPlan"}))?;
    assert_eq!(cached["groups"], expected);
    assert_eq!(cached["pending"], json!([]));
    assert_eq!(before, c.library()?);
    assert_eq!(files(&dest).len(), 5);
    api(
        &c,
        json!({"action":"date","id":ids[0],"value":"2025-06-05T09:00:00"}),
    )?;
    assert_eq!(super::stacks::plan(&c)?.groups, vec![vec![ids[4], ids[3]]]);
    db.execute("UPDATE media SET status='missing' WHERE id=?", [ids[4]])?;
    assert!(super::stacks::plan(&c)?.groups.is_empty());
    db.execute(
        "UPDATE media SET status='', stamp=stamp+1 WHERE id=?",
        [ids[4]],
    )?;
    assert!(!super::stacks::plan(&c)?.pending.is_empty());
    Ok(())
}

#[test]
fn stacks_respect_date_video_and_orientation_boundaries() -> Result<()> {
    let (_tmp, c, dest, _) = setup()?;
    for i in 0..6 {
        sample(&dest.join(format!("shot-{i}.png")), 65)?
    }
    c.scan()?;
    let db = c.db()?;
    db.execute("UPDATE media SET custom='2026-05-11T23:59:59'", [])?;
    db.execute(
        "UPDATE media SET custom='2026-05-12T00:00:00' WHERE id=6",
        [],
    )?;
    db.execute("UPDATE media SET kind=1 WHERE id=4", [])?;
    db.execute("UPDATE media SET w=53,h=91 WHERE id=3", [])?;
    let planned = super::stacks::plan(&c)?;
    assert_eq!(planned.pending, vec![vec![2, 1]]);
    assert_eq!(
        super::stacks::analyze(&c, &planned.pending)?.groups,
        vec![vec![2, 1]]
    );
    assert!(super::stacks::analyze(&c, &[vec![1; 49]]).is_err());
    Ok(())
}

#[test]
fn repeated_import_raw_pairs_and_collisions() -> Result<()> {
    let (_temp, c, dest, card) = setup()?;
    let a = card.join("DSCF0021.JPG");
    sample(&a, 60)?;
    fs::create_dir(card.join("other"))?;
    let b = card.join("other/DSCF0021.JPG");
    sample(&b, 205)?;
    fs::write(card.join("DSCF0021.RAF"), b"raw companion")?;
    fs::write(card.join("DSCF0022.RAF"), b"raw only")?;
    let batch = transfer::inspect(&c, card.clone())?;
    assert_eq!(batch.warnings.len(), 1);
    assert!(batch.warnings[0].contains("0022"));
    assert_eq!(batch.files.len(), 2);
    let day = batch.files[0].date[..10].replace('-', "/");
    transfer::import(&c, batch, &[0, 1])?;
    assert_eq!(files(&dest).len(), 2);
    let orig = [fs::read(&a)?, fs::read(&b)?];
    for name in ["DSCF0021.JPG", "DSCF0021 (1).JPG"] {
        assert!(orig.contains(&fs::read(dest.join(&day).join(name))?))
    }
    assert_eq!(files(&card).len(), 4);
    fs::copy(&a, card.join("renamed.jpg"))?;
    let again = transfer::inspect(&c, card)?;
    assert!(again.files.is_empty());
    assert_eq!(again.skipped, 3);
    c.scan()?;
    assert_eq!(c.library()?["items"].as_array().unwrap().len(), 2);
    Ok(())
}

#[test]
fn fails_cleanly_if_source_changes_or_disappears() -> Result<()> {
    let (_temp, c, dest, card) = setup()?;
    let file = card.join("example.png");
    sample(&file, 143)?;
    let batch = transfer::inspect(&c, card.clone())?;
    sample(&file, 43)?;
    assert!(transfer::import(&c, batch, &[0]).is_err());
    assert!(files(&dest).is_empty());
    let retry = transfer::inspect(&c, card.clone())?;
    transfer::import(&c, retry, &[0])?;
    assert_eq!(files(&dest).len(), 1);
    assert_eq!(fs::read(&file)?, fs::read(&files(&dest)[0])?);
    assert!(transfer::inspect(&c, dest.clone()).is_err());
    assert!(transfer::export(&c, dest, &[first(&c)], transfer::Export::Original).is_err());
    Ok(())
}

#[test]
fn preview_survives_missing_file_and_wrong_volume_but_export_requires_original() -> Result<()> {
    let (temp, c, dest, _card) = setup()?;
    let path = dest.join("photo.png");
    sample(&path, 20)?;
    c.scan()?;
    let id = first(&c);
    let get = |size: &str| {
        handle(
            &c,
            Request::builder()
                .uri(format!("/{size}/{id}"))
                .body(vec![])
                .unwrap(),
        )
    };
    let state = || Catalog::item(&c.db().unwrap(), id).unwrap().state();
    let thumb = get("thumb")?.into_body();
    assert_eq!(image::load_from_memory(&thumb)?.width(), 91);
    let out = temp.path().join("out");
    fs::create_dir(&out)?;
    c.db()?
        .execute("UPDATE roots SET serial=4294967295 - serial", [])?;
    assert_eq!(state(), "offline");
    assert!(transfer::export(&c, out.clone(), &[id], transfer::Export::Original).is_err());
    c.db()?
        .execute("UPDATE roots SET serial=?", [media::serial(&dest)?])?;
    let hidden = temp.path().join("elsewhere.png");
    fs::rename(&path, &hidden)?;
    c.scan()?;
    assert_eq!(state(), "missing");
    assert_eq!(get("thumb")?.body(), &thumb);
    assert!(get("full").is_err());
    assert!(transfer::export(&c, out.clone(), &[id], transfer::Export::Original).is_err());
    assert!(files(&out).is_empty());
    fs::rename(hidden, &path)?;
    c.scan()?;
    assert_eq!(state(), "");
    fs::write(&path, [])?;
    assert_eq!(state(), "unreadable");
    fs::write(&path, b"damaged")?;
    assert_eq!(state(), "changed");
    c.scan()?;
    assert!(get("thumb").is_err());
    assert_eq!(state(), "unreadable");
    assert!(transfer::export(&c, out, &[id], transfer::Export::Book).is_err());
    Ok(())
}

#[test]
fn albums_favorite_cursor_and_correction_survive_reopen_and_snapshot() -> Result<()> {
    let (_temp, c, dest, _card) = setup()?;
    let photo = dest.join("family.jpg");
    sample(&photo, 70)?;
    let content = fs::read(&photo)?;
    c.scan()?;
    let id = first(&c);
    api(&c, json!({"action":"favorite","id":id,"on":true}))?;
    api(
        &c,
        json!({"action":"date","id":id,"value":"2025-02-15T07:30:00"}),
    )?;
    for name in ["January", "For printing"] {
        let album = api(&c, json!({"action":"album","name":name}))?;
        api(
            &c,
            json!({"action":"membership","id":album,"ids":[id,id],"on":true}),
        )?;
        api(
            &c,
            json!({"action":"cursor","id":album,"year":2025,"cursor":id}),
        )?;
    }
    assert_eq!(c.library()?["albums"][1]["ids"], json!([id]));
    api(&c, json!({"action":"removeAlbum","id":1}))?;
    c.scan()?;
    let reopened = Catalog::open(c.home.clone(), false)?;
    let lib = reopened.library()?;
    assert_eq!(lib["items"][0][7], true);
    assert_eq!(lib["items"][0][3], "2025-02-15T07:30:00");
    assert_eq!(lib["albums"].as_array().unwrap().len(), 1);
    assert_eq!(lib["albums"][0]["ids"], json!([id]));
    assert_eq!(lib["albums"][0]["cursor"], id);
    let snapshot = rusqlite::Connection::open(reopened.snapshot()?)?;
    assert_eq!(
        snapshot.query_row("SELECT count(*) FROM membership", [], |r| r
            .get::<_, i64>(0))?,
        1
    );
    assert_eq!(fs::read(&photo)?, content);
    Ok(())
}

#[test]
fn export_originals_and_book_jpegs() -> Result<()> {
    let (temp, c, dest, _card) = setup()?;
    let original = dest.join("photo.png");
    sample(&original, 29)?;
    c.scan()?;
    let id = first(&c);
    let out = temp.path().join("originals");
    fs::create_dir(&out)?;
    transfer::export(&c, out.clone(), &[id], transfer::Export::Original)?;
    assert_eq!(fs::read(&files(&out)[0])?, fs::read(original)?);
    let out = temp.path().join("book");
    fs::create_dir(&out)?;
    transfer::export(&c, out.clone(), &[id], transfer::Export::Book)?;
    let jpg = &files(&out)[0];
    assert_eq!(media::ext(jpg), "jpg");
    assert_eq!(image::image_dimensions(jpg)?, (91, 53));
    Ok(())
}

#[test]
fn video_seek_and_still_only_export() -> Result<()> {
    let (temp, c, dest, _card) = setup()?;
    fs::write(dest.join("test.mov"), b"0123456789")?;
    c.scan()?;
    let id = first(&c);
    let r = handle(
        &c,
        Request::builder()
            .uri(format!("/video/{id}"))
            .header("Range", "bytes=2-5")
            .body(vec![])?,
    )?;
    assert_eq!(r.status(), 206);
    assert_eq!(r.body(), b"2345");
    assert_eq!(r.headers()["Content-Range"], "bytes 2-5/10");
    assert!(
        transfer::export(&c, temp.path().to_path_buf(), &[id], transfer::Export::Book).is_err()
    );
    Ok(())
}
#[test]
fn review_five_thousand_and_export_a_hundred() -> Result<()> {
    let (temp, c, dest, _) = setup()?;
    // Use small real test images with distinct paths and a shared payload to exercise the
    // complete catalog, selection and copy paths without needing gigabytes of sample data.
    let fixture = temp.path().join("sample.jpg");
    sample(&fixture, 77)?;
    let bytes = fs::read(fixture)?;
    for n in 0..5000 {
        fs::write(dest.join(format!("IMG_{n:04}.jpg")), &bytes)?;
    }
    c.scan()?;
    let library = c.library()?;
    let rows = library["items"].as_array().unwrap();
    assert_eq!(rows.len(), 5000);
    let ids = rows
        .iter()
        .step_by(50)
        .map(|r| r[0].as_i64().unwrap())
        .collect::<Vec<_>>();
    let album = api(&c, json!({"action":"album","name":"Family yearbook"}))?;
    api(
        &c,
        json!({"action":"membership","id":album,"ids":ids,"on":true}),
    )?;
    api(
        &c,
        json!({"action":"cursor","id":album,"cursor":ids[49],"year":2026}),
    )?;
    let other = temp.path().join("restored-catalog");
    fs::create_dir(&other)?;
    fs::copy(c.snapshot()?, other.join("Library.sqlite"))?;
    let restored = Catalog::open(other, false)?;
    let reloaded = restored.library()?;
    assert_eq!(reloaded["albums"][0]["ids"], json!(ids));
    assert_eq!(reloaded["albums"][0]["cursor"], ids[49]);
    let out = temp.path().join("export");
    fs::create_dir(&out)?;
    transfer::export(&restored, out.clone(), &ids, transfer::Export::Book)?;
    let exported = files(&out);
    assert_eq!(exported.len(), 100);
    for p in exported {
        assert_eq!(image::image_dimensions(&p)?, (91, 53));
        assert_eq!(fs::read(p)?, bytes);
    }
    Ok(())
}

#[test]
fn changed_destination_blocks_copy_and_export_does_not_overwrite() -> Result<()> {
    let (temp, c, dest, card) = setup()?;
    sample(&card.join("sample.png"), 11)?;
    let scan = transfer::inspect(&c, card)?;
    c.db()?
        .execute("UPDATE roots SET serial=4294967295-serial", [])?;
    assert!(transfer::import(&c, scan, &[0]).is_err());
    assert!(files(&dest).is_empty());
    c.db()?
        .execute("UPDATE roots SET serial=?", [media::serial(&dest)?])?;
    let a = dest.join("a");
    let b = dest.join("b");
    fs::create_dir(&a)?;
    fs::create_dir(&b)?;
    sample(&a.join("Same.png"), 175)?;
    sample(&b.join("Same.png"), 1)?;
    c.scan()?;
    let data = c.library()?;
    let ids = [
        data["items"][0][0].as_i64().unwrap(),
        data["items"][1][0].as_i64().unwrap(),
    ];
    let out = temp.path().join("out");
    fs::create_dir(&out)?;
    transfer::export(&c, out.clone(), &ids, transfer::Export::Original)?;
    let saved = files(&out);
    assert_eq!(saved.len(), 2);
    assert_ne!(fs::read(&saved[0])?, fs::read(&saved[1])?);
    Ok(())
}

#[test]
fn library_json_matches_library_and_invalidates_on_mutations() -> Result<()> {
    let (_temp, c, dest, _) = setup()?;
    sample(&dest.join("a.jpg"), 40)?;
    sample(&dest.join("b.png"), 180)?;
    c.scan()?;
    let id = first(&c);

    let first_json = c.library_json()?;
    let second_json = c.library_json()?;
    assert!(std::sync::Arc::ptr_eq(&first_json, &second_json));
    let parsed: serde_json::Value = serde_json::from_slice(&first_json)?;
    assert_eq!(parsed, c.library()?);

    api(&c, json!({"action":"favorite","id":id,"on":true}))?;
    let after_fav = c.library_json()?;
    assert!(!std::sync::Arc::ptr_eq(&first_json, &after_fav));
    let parsed_fav: serde_json::Value = serde_json::from_slice(&after_fav)?;
    assert_eq!(parsed_fav, c.library()?);
    assert_eq!(parsed_fav["items"][0][7], true);

    let album = api(&c, json!({"action":"album","name":"Summer"}))?;
    api(
        &c,
        json!({"action":"membership","id":album,"ids":[id],"on":true}),
    )?;
    api(&c, json!({"action":"setting","name":"theme","value":"dark"}))?;
    let after_album: serde_json::Value = serde_json::from_slice(&c.library_json()?)?;
    assert_eq!(after_album, c.library()?);
    assert_eq!(after_album["albums"][0]["ids"], json!([id]));
    assert_eq!(after_album["settings"]["theme"], "dark");
    Ok(())
}

#[test]
fn preview_cache_lru_eviction_and_cache_control_headers() -> Result<()> {
    let cache = super::catalog::PreviewCache::new(1024);
    for i in 0..8 {
        cache.insert(PathBuf::from(format!("k{i}")), std::sync::Arc::new(vec![i as u8; 200]));
        if i == 0 {
            assert!(cache.get(Path::new("k0")).is_some());
        }
    }
    assert!(cache.bytes() <= 1024);
    assert!(cache.len() > 0 && cache.len() <= 5);

    let (_temp, c, dest, _) = setup()?;
    sample(&dest.join("pic.jpg"), 95)?;
    c.scan()?;
    let id = first(&c);
    let item = Catalog::item(&c.db()?, id)?;
    let versioned = handle(
        &c,
        Request::builder()
            .uri(format!("/thumb/{id}?v={}", item.stamp))
            .body(vec![])?,
    )?;
    assert_eq!(
        versioned.headers()["Cache-Control"],
        "private, max-age=31536000, immutable"
    );
    let bench_req = handle(
        &c,
        Request::builder()
            .uri(format!("/thumb/{id}?pass=1"))
            .body(vec![])?,
    )?;
    assert_eq!(bench_req.headers()["Cache-Control"], "no-store");
    let full_req = handle(
        &c,
        Request::builder()
            .uri(format!("/full/{id}?v={}", item.stamp))
            .body(vec![])?,
    )?;
    assert_eq!(full_req.headers()["Cache-Control"], "no-store");
    Ok(())
}

#[test]
fn concurrent_singleflight_preview_and_raw_editor_preview() -> Result<()> {
    let (_temp, c, dest, _) = setup()?;
    let photo = dest.join("wide.jpg");
    image::RgbImage::from_fn(1200, 800, |x, y| {
        image::Rgb([(x % 255) as u8, (y % 255) as u8, 120])
    })
    .save(&photo)?;
    c.scan()?;
    let id = first(&c);
    let item = Catalog::item(&c.db()?, id)?;

    // Concurrent cache-miss requests should deduplicate cleanly and return identical JPEGs.
    let results: Vec<Vec<u8>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..6)
            .map(|_| {
                let cat = std::sync::Arc::clone(&c);
                scope.spawn(move || {
                    media::com_init();
                    handle(
                        &cat,
                        Request::builder()
                            .uri(format!("/thumb/{id}?v={}", item.stamp))
                            .body(vec![])
                            .unwrap(),
                    )
                    .unwrap()
                    .into_body()
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for bytes in &results[1..] {
        assert_eq!(bytes, &results[0]);
    }
    assert!(item.cache(&c, 520).is_file());

    // Raw interactive preview endpoint returns exact RGBA dimensions and pixel count.
    let begin = api(&c, json!({"action":"beginEdit","id":id,"stamp":item.stamp}))?;
    let token = begin["token"].as_u64().unwrap();
    let recipe = json!({"exposure":40,"contrast":20,"warmth":15,"sharpness":25});
    let raw_resp = handle(
        &c,
        Request::builder()
            .method("POST")
            .uri(format!("/adjust/{token}?raw=1"))
            .body(serde_json::to_vec(&json!({"edit":recipe,"quick":true}))?)?,
    )?;
    let w: usize = raw_resp.headers()["X-Width"].to_str()?.parse()?;
    let h: usize = raw_resp.headers()["X-Height"].to_str()?.parse()?;
    assert_eq!(w, 840);
    assert_eq!(h, 560);
    assert_eq!(raw_resp.body().len(), w * h * 4);

    // Saving a tone-only edit pre-populates both edited preview caches immediately.
    api(&c, json!({"action":"saveEdit","token":token,"edit":recipe}))?;
    let updated = Catalog::item(&c.db()?, id)?;
    assert!(updated.cache(&c, 2000).is_file());
    assert!(updated.cache(&c, 520).is_file());
    Ok(())
}

#[test]
fn wic_orientations_match_image_crate_reference() -> Result<()> {
    media::com_init();
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("orient.png");
    let base = image::RgbImage::from_fn(64, 40, |x, y| {
        image::Rgb([
            if x < 32 { 30 } else { 220 },
            if y < 20 { 40 } else { 210 },
            ((x + y) * 2) as u8,
        ])
    });
    base.save(&path)?;
    for orient in 1u32..=8 {
        let mut expected_dyn = image::DynamicImage::ImageRgb8(base.clone());
        expected_dyn.apply_orientation(
            image::metadata::Orientation::from_exif(orient as u8).unwrap(),
        );
        let expected = expected_dyn.into_rgb8();
        let got = media::bitmap(&path, orient, 520)?;
        assert_eq!(got.dimensions(), expected.dimensions(), "orient {orient}");
        assert_eq!(got, expected, "bitmap mismatch for orient {orient}");
        let encoded = media::preview_jpeg(&path, orient, 520, 95)?;
        let decoded = image::load_from_memory(&encoded)?.into_rgb8();
        assert_eq!(
            decoded.dimensions(),
            expected.dimensions(),
            "preview_jpeg dimensions for orient {orient}"
        );
        // Corner quadrants should closely match expected colors (allowing minor JPEG compression).
        for &(cx, cy) in &[(4, 4), (expected.width() - 5, 4), (4, expected.height() - 5)] {
            let e = expected.get_pixel(cx, cy).0;
            let d = decoded.get_pixel(cx, cy).0;
            for ch in 0..3 {
                assert!(
                    e[ch].abs_diff(d[ch]) <= 12,
                    "orient {orient} corner ({cx},{cy}) ch {ch}: expected {} got {}",
                    e[ch],
                    d[ch]
                );
            }
        }
    }
    Ok(())
}

#[test]
fn decode_status_transitions_invalidate_library_json() -> Result<()> {
    let (_temp, c, dest, _) = setup()?;
    sample(&dest.join("good.jpg"), 90)?;
    fs::write(dest.join("corrupt.jpg"), b"not a valid jpeg")?;
    c.scan()?;

    let find_status = |lib: &serde_json::Value, name: &str| -> (i64, String) {
        let row = lib["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r[1].as_str() == Some(name))
            .unwrap();
        (row[0].as_i64().unwrap(), row[9].as_str().unwrap().to_owned())
    };

    let warmed = c.library_json()?;
    let parsed: serde_json::Value = serde_json::from_slice(&warmed)?;
    let (good_id, good_status) = find_status(&parsed, "good.jpg");
    let (corrupt_id, corrupt_status) = find_status(&parsed, "corrupt.jpg");
    assert_eq!(good_status, "");
    assert_eq!(corrupt_status, "");

    assert!(
        handle(
            &c,
            Request::builder()
                .uri(format!("/thumb/{corrupt_id}"))
                .body(vec![])?,
        )
        .is_err()
    );
    let after_fail = c.library_json()?;
    assert!(!std::sync::Arc::ptr_eq(&warmed, &after_fail));
    let after_fail_json: serde_json::Value = serde_json::from_slice(&after_fail)?;
    assert_eq!(after_fail_json, c.library()?);
    assert_eq!(find_status(&after_fail_json, "corrupt.jpg").1, "unreadable");

    c.db()?.execute(
        "UPDATE media SET status='unreadable' WHERE id=?",
        [good_id],
    )?;
    c.invalidate_library();
    let before_recover = c.library_json()?;
    let before_recover_json: serde_json::Value = serde_json::from_slice(&before_recover)?;
    assert_eq!(find_status(&before_recover_json, "good.jpg").1, "unreadable");

    assert!(
        handle(
            &c,
            Request::builder()
                .uri(format!("/thumb/{good_id}"))
                .body(vec![])?,
        )
        .is_ok()
    );
    let after_recover = c.library_json()?;
    assert!(!std::sync::Arc::ptr_eq(&before_recover, &after_recover));
    let after_recover_json: serde_json::Value = serde_json::from_slice(&after_recover)?;
    assert_eq!(after_recover_json, c.library()?);
    assert_eq!(find_status(&after_recover_json, "good.jpg").1, "");
    Ok(())
}

fn get(c: &Shared, uri: String) -> Result<Vec<u8>> {
    Ok(handle(c, Request::builder().uri(uri).body(vec![])?)?.into_body())
}
fn edit(recipe: serde_json::Value) -> super::edits::Edit {
    super::edits::Edit::parse(&recipe.to_string()).unwrap()
}
fn pixel(recipe: serde_json::Value, rgb: [u8; 3]) -> [i32; 3] {
    let img = image::RgbImage::from_pixel(4, 4, image::Rgb(rgb));
    edit(recipe).apply(img).get_pixel(1, 1).0.map(i32::from)
}
fn chart() -> image::RgbImage {
    image::RgbImage::from_fn(96, 64, |x, y| {
        image::Rgb([(x * 2 + 30) as u8, (y * 3 + 20) as u8, (220 - x - y) as u8])
    })
}
// Gray steps with muted color patches, graded the same way across the whole photo.
fn graded(w: u32, h: u32, grade: impl Fn(f32) -> [f32; 3]) -> image::RgbImage {
    let hues = [[1.2, 0.95, 0.8], [0.85, 1.12, 0.8], [0.8, 0.95, 1.25], [1., 1., 1.]];
    image::RgbImage::from_fn(w, h, |x, y| {
        let l = x as f32 / (w - 1) as f32;
        let hue = hues[(y * 8 / h) as usize % 4];
        let tint = grade(l);
        image::Rgb(std::array::from_fn(|i| (l * 255. * hue[i] + tint[i]) as u8))
    })
}
fn is_gray(img: &image::RgbImage) -> bool {
    img.pixels().all(|p| p[0] == p[1] && p[1] == p[2])
}
fn chroma(img: &image::RgbImage) -> u64 {
    img.pixels()
        .map(|p| (p.0.iter().max().unwrap() - p.0.iter().min().unwrap()) as u64)
        .sum()
}
fn builtin() -> Vec<serde_json::Value> {
    super::grading::builtin_looks().as_array().unwrap().clone()
}

#[test]
fn legacy_recipes_render_through_the_original_path() -> Result<()> {
    use super::edits::Edit;
    let img = chart();
    assert_eq!(Edit::default().apply(img.clone()), img);
    let old = json!({"turns":0,"flip":false,"angle":0,"crop":[0.0,0.0,1.0,1.0],"exposure":35,
        "contrast":20,"highlights":-15,"shadows":25,"warmth":18,"saturation":10,"vibrance":12,
        "sharpness":0,"mono":false});
    assert!(!edit(old.clone()).has_grading());
    // Recorded from the build before grading existed.
    let out = edit(old.clone()).apply(img.clone());
    let sum = out.as_raw().iter().map(|&v| v as u64).sum::<u64>();
    let at = |x, y| out.get_pixel(x, y).0;
    assert_eq!(
        (sum, at(0, 0), at(40, 30), at(95, 63)),
        (2705081, [34, 18, 255], [131, 125, 179], [255, 241, 24])
    );
    // Neutral grading values change nothing.
    let mut new = old;
    for (key, value) in [("look", json!("velvia_50")), ("look_strength", json!(0))] {
        new[key] = value;
    }
    assert_eq!(edit(new).apply(img), out);
    Ok(())
}

#[test]
fn grading_rejects_invalid_recipes() {
    use super::edits::Edit;
    use super::grading::{MatchLook, analyze_samples};
    for recipe in [
        json!({"tint":101}),
        json!({"tint":-101}),
        json!({"fade":-1}),
        json!({"fade":101}),
        json!({"grain":-1}),
        json!({"grain":101}),
        json!({"look_strength":101}),
        json!({"look_strength":-1}),
        json!({"match_tone":-1}),
        json!({"match_tone":101}),
        json!({"grade_shadows":{"hue":361}}),
        json!({"grade_shadows":{"hue":-1}}),
        json!({"grade_midtones":{"sat":101}}),
        json!({"grade_midtones":{"sat":-1}}),
        json!({"grade_highlights":{"lum":-101}}),
        json!({"grade_highlights":{"glow":4}}),
        json!({"look":"instant_film"}),
        json!({"custom_lut":"abc"}),
        json!({"custom_lut":"g".repeat(64)}),
        json!({"custom_lut":"a".repeat(65)}),
        json!({"custom_lut":"a".repeat(64),"look":"portra_400"}),
        json!({"custom_lut":"a".repeat(64),"look":"lut_c200"}),
        json!({"unknown":1}),
    ] {
        assert!(Edit::parse(&recipe.to_string()).is_err(), "{recipe}");
    }
    let good = analyze_samples(&[chart()], "Chart".into()).unwrap();
    good.validate().unwrap();
    let value = serde_json::to_value(&good).unwrap();
    assert!(Edit::parse(&json!({"match_look":value}).to_string()).is_ok());
    let both = json!({"look":"portra_400","match_look":value});
    assert!(Edit::parse(&both.to_string()).is_err());
    let both = json!({"custom_lut":"a".repeat(64),"match_look":value});
    assert!(Edit::parse(&both.to_string()).is_err());
    let broken: [fn(&mut MatchLook); 9] = [
        |m| m.version = 2,
        |m| m.l_curve[3] = m.l_curve[4] + 0.1,
        |m| m.l_curve[8] = 1.2,
        |m| m.zone_a[0] = f32::NAN,
        |m| m.global_sat = f32::INFINITY,
        |m| m.hue_shift[2] = 0.7,
        |m| m.swatches[1] = "url(x)".into(),
        |m| m.label = "x".repeat(81),
        |m| m.mono = -0.1,
    ];
    for change in broken {
        let mut look = good.clone();
        change(&mut look);
        assert!(look.validate().is_err(), "{look:?}");
    }
}

#[test]
fn every_builtin_look_is_distinct_and_in_character() {
    let looks = builtin();
    let count = |c: &str| looks.iter().filter(|l| l["category"] == c).count();
    assert_eq!((count("film"), count("everyday"), count("lut")), (10, 8, 16));
    let img = chart();
    let mut seen = std::collections::HashSet::from([img.as_raw().clone()]);
    for look in &looks {
        let id = look["id"].as_str().unwrap();
        let out = edit(json!({"look":id})).apply(img.clone());
        assert_eq!(edit(json!({"look":id,"look_strength":0})).apply(img.clone()), img);
        assert!(seen.insert(out.as_raw().clone()), "{id} matches another look");
        let gray = is_gray(&out);
        assert_eq!(gray, look["mono"] == true && id != "timeless_sepia", "{id}");
        // Tones stay in order, so skies and skin never invert.
        let ramp = image::RgbImage::from_fn(256, 1, |x, _| image::Rgb([x as u8; 3]));
        let ramp = edit(json!({"look":id})).apply(ramp);
        let lum = |x| {
            let [r, g, b] = ramp.get_pixel(x, 0).0.map(i32::from);
            r * 54 + g * 183 + b * 19
        };
        assert!((1..256).all(|x| lum(x) + 256 >= lum(x - 1)), "{id}");
        // Stocks printed on paper or cinema film have a softer white.
        let white = if look["category"] == "lut" { 205 } else { 225 };
        assert!(lum(255) > white * 256 && lum(0) < 40 * 256, "{id}");
    }
    let warmth = |id: &str, v: u8| {
        let [r, _, b] = pixel(json!({"look":id}), [v; 3]);
        r - b
    };
    for id in ["portra_400", "gold_200", "golden_hour", "timeless_sepia"] {
        assert!(warmth(id, 128) > 5, "{id}");
    }
    assert!(warmth("cinestill_800t", 45) < -5 && warmth("cinestill_800t", 205) > 5);
    let velvia = edit(json!({"look":"velvia_50"})).apply(img.clone());
    let chrome = edit(json!({"look":"classic_chrome"})).apply(img.clone());
    assert!(chroma(&velvia) > chroma(&img) * 11 / 10 && chroma(&chrome) < chroma(&img));
}

#[test]
fn color_wheels_fade_tint_and_grain_stay_in_their_lane() {
    let wheel = |zone: &str| {
        let mut e = json!({});
        e[zone] = json!({"hue":230,"sat":80,"lum":0});
        e
    };
    let shift = |zone: &str, v: u8| {
        let [r, _, b] = pixel(wheel(zone), [v; 3]);
        b - r
    };
    assert!(shift("grade_shadows", 45) > 25 && shift("grade_shadows", 252) <= 2);
    assert!(shift("grade_highlights", 200) > 25 && shift("grade_highlights", 8) <= 2);
    assert!(shift("grade_midtones", 118) > 30);
    // Tinting keeps brightness. Only the luminance control moves it.
    let [r, g, b] = pixel(wheel("grade_midtones"), [118; 3]);
    assert!(((r * 54 + g * 183 + b * 19) / 256 - 118).abs() < 14);
    assert!(pixel(json!({"grade_shadows":{"lum":60}}), [40; 3])[0] > 48);
    assert!(pixel(json!({"grade_highlights":{"lum":-60}}), [220; 3])[0] < 212);

    let black = pixel(json!({"fade":60}), [0; 3]);
    assert!(black[0] > 8 && black[0] == black[1] && black[1] == black[2]);
    assert_eq!(pixel(json!({"fade":60}), [255; 3]), [255; 3]);
    let [r, g, b] = pixel(json!({"tint":60}), [128; 3]);
    assert!(r > g && b > g);
    let [r, g, b] = pixel(json!({"tint":-60}), [128; 3]);
    assert!(g > r && g > b);
    assert!(is_gray(&edit(json!({"mono":true,"look":"gold_200","tint":20})).apply(chart())));

    let grain = edit(json!({"grain":60}));
    let gray = image::RgbImage::from_pixel(1000, 700, image::Rgb([128; 3]));
    let noisy = grain.apply(gray.clone());
    assert!(noisy != gray && noisy == grain.apply(gray.clone()) && is_gray(&noisy));
    assert_eq!(edit(json!({"grain":0})).apply(gray.clone()), gray);
    let mean = noisy.pixels().map(|p| p[0] as f64).sum::<f64>() / 700_000.;
    assert!((mean - 128.).abs() < 1.5, "{mean}");
    for v in [0, 255] {
        let flat = image::RgbImage::from_pixel(64, 64, image::Rgb([v; 3]));
        assert_eq!(grain.apply(flat.clone()), flat);
    }
}

#[test]
fn sample_looks_transfer_color_fade_and_monochrome() {
    use super::grading::{MatchLook, analyze_samples};
    let read = |images: &[image::RgbImage]| analyze_samples(images, "Sample".into()).unwrap();
    let on = |look: &MatchLook, v: u8| pixel(json!({"match_look":look}), [v; 3]);
    let vintage = graded(300, 200, |l| {
        [45. * (1. - l) + 14., 38. * (1. - l) + 4., 30. * (1. - l) - 18.]
    });
    let warm = read(std::slice::from_ref(&vintage));
    let [r, _, b] = on(&warm, 128);
    assert!(r - b > 8 && on(&warm, 2)[0] > 8, "{warm:?}");
    assert!(warm.summary.contains("Warm") && warm.mono < 0.5, "{warm:?}");

    let split = read(&[graded(300, 200, |l| {
        if l < 0.45 { [-14., 6., 16.] } else { [16., 4., -26.] }
    })]);
    let ([r, _, b], [hr, _, hb]) = (on(&split, 50), on(&split, 200));
    assert!(b > r + 4 && hr > hb + 4, "{split:?}");

    let silver = image::RgbImage::from_fn(200, 200, |x, y| image::Rgb([((x + y) / 2) as u8; 3]));
    let mono = read(&[silver.clone()]);
    assert!(mono.mono > 0.85, "{mono:?}");
    let recipe = json!({"match_look":mono});
    assert!(
        edit(recipe)
            .apply(chart())
            .pixels()
            .all(|p| p.0.iter().max().unwrap() - p.0.iter().min().unwrap() <= 6)
    );
    let sepia = image::RgbImage::from_fn(200, 200, |x, y| {
        let v = (x + y) as f32 * 0.55;
        image::Rgb([(v * 1.07 + 8.) as u8, v as u8, (v * 0.82) as u8])
    });
    let toned = read(&[sepia]);
    let [r, _, b] = on(&toned, 128);
    assert!(toned.mono > 0.85 && r - b > 10, "{toned:?}");

    // Size and order do not matter, and repeating a sample changes nothing.
    let cool = graded(90, 60, |_| [-22., 0., 24.]);
    assert_eq!(read(&[vintage.clone(), vintage.clone()]), warm);
    let both = read(&[vintage.clone(), cool.clone()]);
    assert_eq!(both, read(&[cool.clone(), vintage]));
    let cool = read(&[cool]);
    assert!(cool.zone_b[2] < both.zone_b[2] && both.zone_b[2] < warm.zone_b[2]);
    assert!((both.zone_b[2] - (cool.zone_b[2] + warm.zone_b[2]) / 2.).abs() < 0.001);
    assert!(analyze_samples(&[], "None".into()).is_err());

    // An ordinary photo is not a grade, so matching it stays subtle.
    let ordinary = image::RgbImage::from_fn(300, 200, |x, y| {
        let v = 12. + 236. * (x as f32 / 299.).powf(1.35);
        let swing = [26., 0., -26.].map(|k| k * ((y / 50) as f32 - 1.5) / 1.5);
        image::Rgb(swing.map(|k| (v + k) as u8))
    });
    let plain = read(&[ordinary]);
    for v in [40, 128, 215] {
        assert!(on(&plain, v).iter().all(|c| (c - v as i32).abs() < 22), "{plain:?}");
    }

    // Extreme samples still leave a usable photo.
    for v in [3, 252] {
        let flat = read(&[image::RgbImage::from_pixel(64, 64, image::Rgb([v; 3]))]);
        assert!(on(&flat, 245)[0] > 180 && on(&flat, 128)[0] > 60 && on(&flat, 15)[0] < 90);
    }
}

#[test]
fn saved_presets_match_samples_and_export() -> Result<()> {
    let (temp, c, dest, card) = setup()?;
    let photo = dest.join("target.png");
    chart().save(&photo)?;
    graded(320, 200, |_| [18., 4., -20.]).save(card.join("mood.png"))?;
    fs::write(card.join("broken.jpg"), b"not a photo")?;
    fs::write(card.join("notes.txt"), b"text")?;
    c.scan()?;
    let id = first(&c);
    let begin = || -> Result<serde_json::Value> {
        let stamp = Catalog::item(&c.db()?, id)?.stamp;
        api(&c, json!({"action":"beginEdit","id":id,"stamp":stamp}))
    };
    let session = begin()?;
    let token = session["token"].as_u64().unwrap();
    assert_eq!(session["builtinLooks"].as_array().unwrap().len(), 34);
    assert_eq!(session["customPresets"], json!([]));

    // Only registered files are ever read, by key.
    let call = |action: &str, extra: serde_json::Value| {
        let mut v = json!({"action":action,"token":token});
        v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        api(&c, v)
    };
    let add = |name: &str| super::edits::add_files(&c, token, vec![card.join(name)]);
    assert!(add("notes.txt").is_err() && add("absent.jpg").is_err());
    assert!(call("matchLook", json!({"keys":[]})).is_err());
    assert!(call("matchLook", json!({"keys":[999999]})).is_err());
    let mood = add("mood.png")?[0]["key"].clone();
    let broken = add("broken.jpg")?[0]["key"].clone();
    assert_eq!(add("mood.png")?[0]["key"], mood);
    let library = call("addLibrarySample", json!({"id":id}))?;
    assert_eq!(library["name"], "target.png");
    assert!(call("matchLook", json!({"keys":[broken]})).is_err());
    let matched = call("matchLook", json!({"keys":[mood, broken]}))?;
    assert_eq!(matched["skipped"], json!(["broken.jpg"]));
    let look = &matched["match_look"];
    let thumb = image::load_from_memory(&get(&c, format!("/sample-thumb/{token}/{mood}"))?)?;
    assert_eq!((thumb.width(), thumb.height()), (240, 150));
    let left = call("removeSample", json!({"key":broken}))?;
    assert_eq!(left.as_array().unwrap().len(), 2);
    call("clearSamples", json!({}))?;
    assert!(get(&c, format!("/sample-thumb/{token}/{mood}")).is_err());
    for n in 0..17 {
        sample(&card.join(format!("{n}.png")), n)?;
    }
    let many = (0..17).map(|n| card.join(format!("{n}.png"))).collect();
    let capped = super::edits::add_files(&c, token, many)?;
    assert_eq!(capped.as_array().unwrap().len(), 16);
    assert!(add("mood.png").is_err());

    let save = |name: &str, recipe: serde_json::Value| {
        api(&c, json!({"action":"savePreset","name":name,"recipe":recipe}))
    };
    let film = json!({"look":"portra_400","grain":14,"warmth":8,"grade_shadows":{"hue":220,"sat":20,"lum":0}});
    let manual = save("  Beach days ", film.clone())?;
    assert_eq!((&manual["name"], &manual["category"]), (&json!("Beach days"), &json!("custom")));
    assert!(manual["recipe"].get("crop").is_none());
    let mood = save("Mood", json!({"match_look":look}))?;
    assert_eq!(&mood["recipe"]["match_look"], look);
    for (name, recipe) in [
        ("Cropped", json!({"crop":[0.0,0.0,0.5,0.5]})),
        ("Turned", json!({"turns":1})),
        ("Bad", json!({"fade":400})),
        ("beach DAYS", film.clone()),
        ("   ", film.clone()),
        (&"x".repeat(61), film.clone()),
    ] {
        assert!(save(name, recipe).is_err(), "{name}");
    }
    let rename = |id: &serde_json::Value, name: &str| {
        api(&c, json!({"action":"renamePreset","id":id,"name":name}))
    };
    assert_eq!(rename(&manual["id"], "Lake days")?["name"], "Lake days");
    assert!(rename(&manual["id"], "mood").is_err() && rename(&json!(99), "New").is_err());

    // Every look has a live thumbnail of the open photo.
    let route = |key: &str| get(&c, format!("/look-thumb/{token}/{key}"));
    let plain = route("none")?;
    let custom = format!("custom:{}", manual["id"]);
    for key in ["builtin:portra_400", &custom, &format!("custom:{}", mood["id"])] {
        let bytes = route(key)?;
        assert_ne!(bytes, plain);
        assert_eq!(image::load_from_memory(&bytes)?.width(), 96);
    }
    for key in ["builtin:none", "custom:99", "custom:x", "other"] {
        assert!(route(key).is_err(), "{key}");
    }

    let copy = c.snapshot()?;
    let names = |db: &rusqlite::Connection| -> Result<Vec<String>> {
        let list = serde_json::to_value(super::edits::list_presets(db)?)?;
        Ok(list
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap().to_owned())
            .collect())
    };
    assert_eq!(names(&rusqlite::Connection::open(copy)?)?, ["Mood", "Lake days"]);
    let reopened = Catalog::open(c.home.clone(), false)?;
    assert_eq!(names(&*reopened.db()?)?, ["Mood", "Lake days"]);

    // Saved photos carry the whole recipe, so they outlive the preset.
    let original = fs::read(&photo)?;
    let mut token = session["token"].clone();
    for (n, recipe) in [film, json!({"match_look":look,"look_strength":80})].into_iter().enumerate() {
        api(&c, json!({"action":"saveEdit","token":token,"edit":recipe}))?;
        let shown = get(&c, format!("/screen/{id}"))?;
        let preset = [&manual, &mood][n];
        api(&c, json!({"action":"deletePreset","id":preset["id"]}))?;
        assert_eq!(get(&c, format!("/screen/{id}"))?, shown);
        for mode in [transfer::Export::Edited, transfer::Export::Book] {
            let out = temp.path().join(format!("out-{n}-{}", mode == transfer::Export::Book));
            fs::create_dir(&out)?;
            transfer::export(&c, out.clone(), &[id], mode)?;
            let img = image::open(&files(&out)[0])?.into_rgb8();
            assert_eq!(img.dimensions(), (96, 64));
            assert!(img != chart());
        }
        let next = begin()?;
        assert_eq!(next["edit"]["look_strength"], [100, 80][n]);
        token = next["token"].clone();
    }
    assert!(names(&*c.db()?)?.is_empty());
    // Leftover values that no longer matter do not count as an edit.
    let neutral = json!({"look_strength":40,"match_tone":10,"grade_midtones":{"hue":200}});
    let cleared = api(&c, json!({"action":"saveEdit","token":token,"edit":neutral}))?;
    assert!(cleared.is_null());
    assert_eq!(fs::read(&photo)?, original);
    Ok(())
}

fn post(c: &Shared, uri: &str, name: &str, body: &[u8]) -> Result<serde_json::Value> {
    let req = Request::builder()
        .method("POST")
        .uri(uri)
        .header("X-Filename", name)
        .body(body.to_vec())?;
    Ok(serde_json::from_slice(handle(c, req)?.body())?)
}
/// One photo in a fresh library, and the arguments that open it in the editor.
fn one_photo() -> Result<(TempDir, Shared, PathBuf, i64)> {
    let (temp, c, dest, _) = setup()?;
    let photo = dest.join("target.png");
    chart().save(&photo)?;
    c.scan()?;
    let id = first(&c);
    Ok((temp, c, photo, id))
}
fn open_editor(c: &Shared, id: i64) -> Result<serde_json::Value> {
    let stamp = Catalog::item(&c.db()?, id)?.stamp;
    api(c, json!({"action":"beginEdit","id":id,"stamp":stamp}))
}
fn export_image(c: &Shared, dir: PathBuf, id: i64, mode: transfer::Export) -> Result<image::RgbImage> {
    fs::create_dir(&dir)?;
    transfer::export(c, dir.clone(), &[id], mode)?;
    Ok(image::open(&files(&dir)[0])?.into_rgb8())
}
/// The average difference per channel, from 0 to 255.
fn distance(a: &image::RgbImage, b: &image::RgbImage) -> f64 {
    assert_eq!(a.dimensions(), b.dimensions());
    let sum: u64 = a.as_raw().iter().zip(b.as_raw()).map(|(a, b)| a.abs_diff(*b) as u64).sum();
    sum as f64 / a.as_raw().len() as f64
}
/// A `.cube` table with `size` points per axis. Red varies fastest.
fn cube(size: usize, head: &str, color: impl Fn([f32; 3]) -> [f32; 3]) -> String {
    let mut out = format!("{head}\nLUT_3D_SIZE {size}\n");
    let at = |i: usize| i as f32 / (size - 1) as f32;
    for b in 0..size {
        for g in 0..size {
            for r in 0..size {
                let [r, g, b] = color([at(r), at(g), at(b)]);
                out.push_str(&format!("{r:.6} {g:.6} {b:.6}\n"));
            }
        }
    }
    out
}

#[test]
fn bundled_film_luts_render_blend_and_export() -> Result<()> {
    use super::grading::CubeLut;
    let (temp, c, _, id) = one_photo()?;
    let img = chart();
    let luts: Vec<_> = builtin().into_iter().filter(|l| l["category"] == "lut").collect();
    assert_eq!(luts.len(), 16);
    let mut seen = std::collections::HashSet::new();
    for look in &luts {
        let name = look["id"].as_str().unwrap();
        let at = |strength: i32| {
            edit(json!({"look":name,"look_strength":strength})).apply(img.clone())
        };
        let full = at(100);
        assert!(distance(&full, &img) > 2., "{name}");
        assert!(seen.insert(full.as_raw().clone()), "{name}");
        assert_eq!(at(0), img, "{name}");
        // Half strength sits between the photo and the full look.
        let half = at(50);
        let (near, far, whole) =
            (distance(&half, &img), distance(&half, &full), distance(&full, &img));
        assert!(near > 0.3 * whole && far > 0.3 * whole && near + far < 1.25 * whole, "{name}");

        let token = open_editor(&c, id)?["token"].clone();
        let recipe = json!({"look":name});
        assert!(!get(&c, format!("/look-thumb/{token}/builtin:{name}"))?.is_empty());
        api(&c, json!({"action":"saveEdit","token":token,"edit":recipe}))?;
        for (kind, mode) in [("edited", transfer::Export::Edited), ("book", transfer::Export::Book)] {
            let out = export_image(&c, temp.path().join(format!("{name}-{kind}")), id, mode)?;
            assert!(distance(&out, &full) < 3., "{name} {kind}");
        }
    }
    // The whole pipeline reproduces the original table, including its vivid colors.
    let table = CubeLut::from_lut16(&fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("luts/olut_P13_sl.lut16"),
    )?)?;
    for rgb in [[255, 0, 0], [0, 0, 255], [40, 200, 90], [210, 160, 130], [128; 3]] {
        let want = table.sample(rgb.map(|v| v as f32 / 255.));
        let got = pixel(json!({"look":"lut_portra_800"}), rgb);
        for k in 0..3 {
            assert!((got[k] as f32 - want[k] * 255.).abs() < 2.5, "{rgb:?} {got:?} {want:?}");
        }
    }
    // Wheels, fade and black and white still work on top.
    let base = pixel(json!({"look":"lut_c200"}), [60; 3]);
    let blue = json!({"look":"lut_c200","grade_shadows":{"hue":260,"sat":80,"lum":0}});
    assert!(pixel(blue, [60; 3])[2] > base[2] + 5);
    assert!(pixel(json!({"look":"lut_provia_100f","fade":60}), [0; 3])[0] > 8);
    assert!(is_gray(&edit(json!({"look":"lut_c200","mono":true})).apply(img)));
    Ok(())
}

#[test]
fn cube_files_parse_resample_and_reject_bad_input() -> Result<()> {
    use super::grading::CubeLut;
    let swap = |[r, g, b]: [f32; 3]| [b, r * 0.5, g];
    let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.002);
    let probes = [[0., 0., 0.], [1., 1., 1.], [0.2, 0.7, 0.4], [0.9, 0.1, 0.55], [0.33, 0.33, 0.9]];
    let head = "# Made for a test\nTITLE \"Warm Evening\"\n\nDOMAIN_MIN 0.0 0.0 0.0\nDOMAIN_MAX 1.0 1.0 1.0";
    for text in [cube(5, head, swap), cube(5, head, swap).replace('\n', "\r\n")] {
        let (title, lut) = CubeLut::parse_cube(&text)?;
        assert_eq!((title.as_deref(), lut.size()), (Some("Warm Evening"), 5));
        let again = CubeLut::from_lut16(&lut.to_lut16())?;
        for p in probes {
            assert!(near(lut.sample(p), swap(p)) && near(again.sample(p), swap(p)), "{p:?}");
        }
    }
    // Large tables shrink. A wider input range still maps 0 to 1 correctly.
    let (title, big) = CubeLut::parse_cube(&cube(41, "", swap))?;
    assert_eq!((title, big.size(), big.to_lut16().len()), (None, 33, 215_630));
    let range = "DOMAIN_MIN -1 -1 -1\nDOMAIN_MAX 3 3 3";
    let (_, wide) = CubeLut::parse_cube(&cube(9, range, |v| swap(v.map(|x| (x * 4. - 1.).clamp(0., 1.)))))?;
    for p in probes {
        assert!(near(big.sample(p), swap(p)), "{p:?}");
    }
    // Clamping inside the first cells is linear, so compare on the grid.
    for p in [[0., 0.5, 1.], [0.5, 0.5, 0.5], [1., 0., 0.5]] {
        assert!(near(wide.sample(p), swap(p)), "{p:?} {:?}", wide.sample(p));
    }

    let small = |head: &str, rows: &str| format!("{head}\nLUT_3D_SIZE 2\n{rows}");
    let rows = "0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n";
    assert!(CubeLut::parse_cube(&small("VENDOR_NOTE x", rows)).is_ok());
    let one = CubeLut::parse_cube("LUT_1D_SIZE 2\n0 0 0\n1 1 1\n").err().unwrap();
    assert!(one.to_string().contains("1D"));
    for text in [
        String::new(),
        "just some notes".into(),
        rows.into(),
        small("", ""),
        small("", &rows[6..]),
        small("", &format!("{rows}0 0 0\n")),
        small("", &rows.replacen("0 0 0", "0 0", 1)),
        small("", &rows.replacen("0 0 0", "0 0 0 0", 1)),
        small("", &rows.replacen("0 0 0", "nan 0 0", 1)),
        small("", &rows.replacen("0 0 0", "0 inf 0", 1)),
        small("", &rows.replacen("0 0 0", "0 x 0", 1)),
        small("DOMAIN_MIN 1 1 1", rows),
        small("DOMAIN_MAX 1 0 1", rows),
        small("DOMAIN_MAX 1 1", rows),
        small("LUT_1D_SIZE 2", rows),
        "LUT_3D_SIZE 1\n0 0 0\n".into(),
        "LUT_3D_SIZE 130\n".into(),
        "LUT_3D_SIZE many\n".into(),
    ] {
        assert!(CubeLut::parse_cube(&text).is_err(), "{text}");
    }
    let good = big.to_lut16();
    let mut size = good.clone();
    size[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    for bytes in [&good[..good.len() - 1], &good[..7], b"LUT2aaaaaaaa", &size, b""] {
        assert!(CubeLut::from_lut16(bytes).is_err());
    }
    Ok(())
}

#[test]
fn imported_luts_persist_and_outlive_their_preset() -> Result<()> {
    let (temp, c, photo, id) = one_photo()?;
    let original = fs::read(&photo)?;
    let warm = cube(17, "TITLE \"Warm Evening\"", |[r, g, b]| [r.powf(0.8), g, b * 0.7]);
    let count = |c: &Shared, table: &str| -> Result<i64> {
        Ok(c.db()?.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))?)
    };

    // Dropped files. Names never collide and equal tables are stored once.
    let first = post(&c, "/lut-upload", "holiday%20look.cube", warm.as_bytes())?;
    assert_eq!(first["preset"]["name"], "Warm Evening");
    let sha = first["preset"]["recipe"]["custom_lut"].as_str().unwrap().to_owned();
    assert_eq!((sha.len(), &first["preset"]["recipe"]["look_strength"]), (64, &json!(100)));
    for name in ["holiday look", "holiday look 2"] {
        let next = post(&c, "/lut-upload", "holiday%20look.cube", warm.as_bytes())?;
        assert_eq!(next["preset"]["name"], name);
    }
    assert_eq!((count(&c, "lut_blobs")?, count(&c, "presets")?), (1, 3));
    for body in [&b"not a lut"[..], b"", b"LUT1\x21\0\0\0abc", b"\xff\xd8\xff\xe0"] {
        assert!(post(&c, "/lut-upload", "bad.cube", body).is_err());
    }
    assert!(post(&c, "/lut-upload", "big.cube", &vec![b'#'; 16 * 1024 * 1024 + 1]).is_err());
    assert!(get(&c, "/lut-upload".into()).is_err());
    assert_eq!((count(&c, "lut_blobs")?, count(&c, "presets")?), (1, 3));

    // Files chosen in the Windows dialog.
    let folder = temp.path().join("luts");
    fs::create_dir(&folder)?;
    fs::write(folder.join("Cool.cube"), cube(40, "", |[r, g, b]| [r * 0.7, g, b]))?;
    fs::write(folder.join("Notes.cube"), "text")?;
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("luts/olut_C01_sl.lut16"),
        folder.join("Cinema.lut16"),
    )?;
    let paths = ["Cool.cube", "Notes.cube", "Cinema.lut16", "Gone.cube"].map(|n| folder.join(n));
    let added = super::edits::add_lut_files(&c, paths.to_vec())?;
    let names = |list: &serde_json::Value| -> Vec<String> {
        let name = |v: &serde_json::Value| v["name"].as_str().unwrap().to_owned();
        list.as_array().unwrap().iter().map(name).collect()
    };
    assert_eq!(names(&added["imported"]), ["Cool", "Cinema"]);
    assert_eq!(names(&added["skipped"]), ["Notes.cube", "Gone.cube"]);
    assert_eq!(added["customPresets"].as_array().unwrap().len(), 5);
    assert_eq!(count(&c, "lut_blobs")?, 3);

    // Live thumbnails, drafts and strength.
    let session = open_editor(&c, id)?;
    let token = &session["token"];
    assert_eq!(session["customPresets"].as_array().unwrap().len(), 5);
    let plain = get(&c, format!("/look-thumb/{token}/none"))?;
    for preset in session["customPresets"].as_array().unwrap() {
        assert_ne!(get(&c, format!("/look-thumb/{token}/custom:{}", preset["id"]))?, plain);
    }
    let draft = |strength: i32| -> Result<Vec<u8>> {
        let edit = json!({"custom_lut":sha,"look_strength":strength});
        let req = Request::builder()
            .method("POST")
            .uri(format!("/adjust/{token}?raw=1"))
            .body(serde_json::to_vec(&json!({"edit":edit,"quick":true}))?)?;
        Ok(handle(&c, req)?.into_body())
    };
    let (none, half, full) = (draft(0)?, draft(50)?, draft(100)?);
    assert!(none != half && half != full);
    assert!(none.chunks(4).zip(chart().pixels()).all(|(a, b)| a[..3] == b.0));

    // Nothing may refer to a table the catalog does not have.
    let absent = json!({"custom_lut":"a".repeat(64)});
    assert!(api(&c, json!({"action":"saveEdit","token":token,"edit":absent})).is_err());
    assert!(api(&c, json!({"action":"savePreset","name":"Absent","recipe":absent})).is_err());

    let recipe = json!({"custom_lut":sha.to_uppercase(),"look_strength":80});
    api(&c, json!({"action":"saveEdit","token":token,"edit":recipe}))?;
    let shown = get(&c, format!("/full/{id}"))?;
    assert!(distance(&image::load_from_memory(&shown)?.into_rgb8(), &chart()) > 3.);
    for preset in session["customPresets"].as_array().unwrap() {
        api(&c, json!({"action":"deletePreset","id":preset["id"]}))?;
    }
    assert_eq!((count(&c, "lut_blobs")?, count(&c, "presets")?), (3, 0));

    // A reopened catalog and a restored snapshot start with an empty memory cache.
    let restored = temp.path().join("restored");
    fs::create_dir(&restored)?;
    fs::copy(c.snapshot()?, restored.join("Library.sqlite"))?;
    for (n, home) in [c.home.clone(), restored].into_iter().enumerate() {
        let c = Catalog::open(home, false)?;
        assert_eq!(get(&c, format!("/full/{id}"))?, shown);
        let want = image::load_from_memory(&shown)?.into_rgb8();
        for (kind, mode) in [("edited", transfer::Export::Edited), ("book", transfer::Export::Book)] {
            let out = export_image(&c, temp.path().join(format!("{kind}-{n}")), id, mode)?;
            assert!(distance(&out, &want) < 2., "{kind}");
        }
        let next = open_editor(&c, id)?;
        assert_eq!((&next["edit"]["custom_lut"], &next["edit"]["look_strength"]), (&json!(sha), &json!(80)));
        // The edited photo can itself be a sample, and it is matched as it looks.
        let token = &next["token"];
        let sample = api(&c, json!({"action":"addLibrarySample","token":token,"id":id}))?;
        let thumb = get(&c, format!("/sample-thumb/{token}/{}", sample["key"]))?;
        let thumb = image::load_from_memory(&thumb)?.into_rgb8();
        assert!(distance(&thumb, &want) < 3. && distance(&thumb, &chart()) > 3.);
    }
    assert_eq!(fs::read(&photo)?, original);
    Ok(())
}

#[test]
fn dropped_samples_upload_match_and_clean_up() -> Result<()> {
    let (temp, c, photo, id) = one_photo()?;
    // Only this test uploads samples, and names start with the process id.
    let folder = std::env::temp_dir().join("plain-album-samples");
    let kept = || -> usize {
        let mine = format!("{}-", std::process::id());
        fs::read_dir(&folder).map_or(0, |list| {
            list.flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with(&mine))
                .count()
        })
    };
    let bytes = |name: &str| -> Result<Vec<u8>> {
        let path = temp.path().join(name);
        graded(300, 200, |_| [18., 4., -20.]).save(&path)?;
        Ok(fs::read(path)?)
    };
    let (png, jpg) = (bytes("a.png")?, bytes("a.jpg")?);
    let session = open_editor(&c, id)?;
    let token = session["token"].clone();
    let uri = format!("/sample-upload/{token}");
    let call = |action: &str, extra: serde_json::Value| {
        let mut v = json!({"action":action,"token":token});
        v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        api(&c, v)
    };

    let first = post(&c, &uri, "Caf%C3%A9%20100%25.png", &png)?;
    assert_eq!(first["name"], "Café 100%.png");
    // The name is only a label. A path in it leads nowhere, and content decides the type.
    let second = post(&c, &uri, "..%2F..%5Cevil%3Aphoto.jpg", &jpg)?;
    assert_eq!(second["name"], "photo.jpg");
    assert_eq!(post(&c, &uri, "scan", &png)?["name"], "scan");
    assert_eq!(kept(), 3);
    let thumb = get(&c, format!("/sample-thumb/{token}/{}", first["key"]))?;
    let thumb = image::load_from_memory(&thumb)?;
    assert_eq!((thumb.width(), thumb.height()), (240, 160));
    let matched = call("matchLook", json!({"keys":[first["key"], second["key"]]}))?;
    assert_eq!(matched["skipped"], json!([]));
    assert!(matched["match_look"]["summary"].as_str().unwrap().contains("Warm"));

    let huge = vec![0xffu8; 64 * 1024 * 1024 + 1];
    for (name, body) in [
        ("notes.txt", &b"hello"[..]),
        ("broken.jpg", b"not a photo"),
        ("cut.png", &png[..20]),
        ("empty.jpg", b""),
        ("huge.jpg", &huge),
    ] {
        assert!(post(&c, &uri, name, body).is_err(), "{name}");
    }
    assert!(post(&c, "/sample-upload/999999", "a.png", &png).is_err());
    assert!(get(&c, uri.clone()).is_err());
    assert_eq!(kept(), 3);

    call("removeSample", json!({"key":first["key"]}))?;
    assert_eq!(kept(), 2);
    call("clearSamples", json!({}))?;
    assert_eq!(kept(), 0);

    // The session limit covers every kind of sample. Files on the PC are never deleted.
    let own = temp.path().join("a.png");
    super::edits::add_files(&c, token.as_u64().unwrap(), vec![own.clone()])?;
    call("addLibrarySample", json!({"id":id}))?;
    for n in 0..14 {
        post(&c, &uri, &format!("{n}.png"), &png)?;
    }
    assert!(post(&c, &uri, "extra.png", &png).is_err());
    assert_eq!(kept(), 14);
    call("endEdit", json!({}))?;
    assert_eq!(kept(), 0);
    assert!(own.is_file() && photo.is_file());

    // Saving, or opening another photo, ends the session too.
    for save in [true, false] {
        let next = open_editor(&c, id)?;
        post(&c, &format!("/sample-upload/{}", next["token"]), "a.png", &png)?;
        assert_eq!(kept(), 1);
        if save {
            api(&c, json!({"action":"saveEdit","token":next["token"],"edit":{"fade":20}}))?;
        } else {
            open_editor(&c, id)?;
        }
        assert_eq!(kept(), 0);
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn linux_window_icon_loads() {
    assert!(super::platform::window_icon().is_some());
}

#[cfg(target_os = "linux")]
#[test]
fn linux_platform_primitives_work() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    assert!(super::platform::free_space(dir)? > 0);
    let _ = super::platform::volume_serial(dir)?;

    let a = dir.join("a.txt");
    let b = dir.join("b.txt");
    let link = dir.join("link.txt");
    fs::write(&a, b"first")?;
    std::os::unix::fs::symlink(&a, &link)?;

    assert!(super::platform::is_regular_entry(&fs::symlink_metadata(dir)?));
    assert!(super::platform::is_regular_entry(&fs::symlink_metadata(&a)?));
    assert!(!super::platform::is_regular_entry(&fs::symlink_metadata(&link)?));

    assert!(super::platform::move_no_replace(&a, &b)?);
    assert!(!a.exists());
    assert_eq!(fs::read(&b)?, b"first");

    let c = dir.join("c.txt");
    fs::write(&c, b"second")?;
    assert!(!super::platform::move_no_replace(&c, &b)?);
    assert_eq!(fs::read(&b)?, b"first");
    assert_eq!(fs::read(&c)?, b"second");
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn linux_video_thumbnail_decodes_with_ffmpeg() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let video = temp.path().join("sample.mp4");
    let status = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-nostdin",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=160x120:d=1",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(&video)
        .status()?;
    assert!(status.success(), "ffmpeg failed to generate test video");

    let img = media::bitmap(&video, 1, 520)?;
    assert!(img.width() > 0 && img.height() > 0);
    let jpg = media::preview_jpeg(&video, 1, 520, 85)?;
    let decoded = image::load_from_memory(&jpg)?.into_rgb8();
    assert_eq!(decoded.dimensions(), img.dimensions());
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn linux_omarchy_theme_parser_handles_dark_and_light_palettes() {
    let aether = r##"
# Generated by Aether
mode = "dark"
accent = "#dedf00"
muted = "#67696f"
background = "#010419"
lighter_background = "#1a1d30"
foreground = "#F3F2D3"
dark_foreground = "#b6b69e"
light_foreground = "#f5f4da"
"##;
    let dark = super::platform::parse_omarchy_colors(aether).unwrap();
    assert!(dark.dark);
    assert_eq!(dark.bg, "#010419");
    assert_eq!(dark.panel, "#1a1d30");
    assert_eq!(dark.accent, "#dedf00");
    // Bright yellow accent must pick a dark foreground for readable primary buttons.
    assert_ne!(dark.accent_fg, "#ffffff");

    let latte = r##"
mode = "light"
accent = #1e66f5 # trailing comment
background = "#eff1f5"
dark_background = "#e3e4e8"
foreground = "#4c4f69"
dark_foreground = "#9ca0b0"
light_foreground = "#5c5f77"
muted = "#acb0be"
"##;
    let light = super::platform::parse_omarchy_colors(latte).unwrap();
    assert!(!light.dark);
    assert_eq!(light.bg, "#eff1f5");
    assert_eq!(light.panel, "#e3e4e8");
    assert_eq!(light.accent, "#1e66f5");
    assert!(super::platform::parse_omarchy_colors("accent = \"#fff\"").is_none());
}
