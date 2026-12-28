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
