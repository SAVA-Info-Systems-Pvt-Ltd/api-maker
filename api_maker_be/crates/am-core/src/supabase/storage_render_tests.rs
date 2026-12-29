//! Pictures as Supabase's Storage gives them : the words are the ones it answered (storage-api 1.112.34, 29 Dec 2026). The live tests need a
//! database with Storage's schema (`AM_TEST_SUPABASE_DB`).

use std::sync::Arc;

use serde_json::json;

use super::super::storage::handle;
use super::*;

/// The options of a query, checked.
fn of_query(query: &str) -> std::result::Result<Transform, String> {
    checks::query(query, &checks::PICTURE).map(|query| Transform::of_options(&query)).map_err(|error| error.message)
}

#[test]
fn what_is_done_is_said_in_the_words_of_storage() {
    for (query, said, in_a_link) in [
        ("", "", ""),
        ("width=32", "width:32,resizing_type:fit", "width:32,resize:undefined"),
        ("height=24&resize=fill", "height:24,resizing_type:fit", "height:24,resize:fill"),
        ("width=32&height=32", "height:32,width:32,resizing_type:fill", "height:32,width:32,resize:undefined"),
        ("width=32&height=32&resize=cover", "height:32,width:32,resizing_type:fill", "height:32,width:32,resize:cover"),
        (
            "width=32&height=32&resize=contain",
            "height:32,width:32,resizing_type:fit",
            "height:32,width:32,resize:contain",
        ),
        ("width=32&height=32&resize=fill", "height:32,width:32,resizing_type:force", "height:32,width:32,resize:fill"),
        ("width=0&height=0", "", ""),
        ("width=2500", "width:2000,resizing_type:fit", "width:2000,resize:undefined"),
        ("width=99999999999999999999", "width:2000,resizing_type:fit", "width:2000,resize:undefined"),
        // The proportions of a box which is too large stay, unless the picture stands inside it.
        ("width=5000&height=10", "height:4,width:2000,resizing_type:fill", "height:4,width:2000,resize:undefined"),
        ("width=10&height=9000", "height:2000,width:2,resizing_type:fill", "height:2000,width:2,resize:undefined"),
        (
            "width=5000&height=10&resize=contain",
            "height:10,width:2000,resizing_type:fit",
            "height:10,width:2000,resize:contain",
        ),
        ("height=1e1", "height:10,resizing_type:fit", "height:10,resize:undefined"),
        ("quality=50&format=webp", "quality:50,format:webp", "quality:50,format:webp"),
        ("format=origin", "", ""),
        ("width=16&gravity=nowe", "width:16,resizing_type:fit,gravity:nowe", "width:16,resize:undefined,gravity:nowe"),
        ("gravity=ea&x_offset=8&y_offset=-4", "gravity:ea:8:-4", "gravity:ea:8:-4"),
        ("gravity=no&y_offset=0.25", "gravity:no:0:0.25", "gravity:no:0:0.25"),
        ("gravity=sm&x_offset=1", "gravity:sm", "gravity:sm"),
        ("gravity=fp&x_offset=0.5&y_offset=1", "gravity:fp:0.5:1", "gravity:fp:0.5:1"),
        ("x_offset=5", "", ""),
    ] {
        let transform = of_query(query).unwrap();
        assert_eq!(transform.steps(false).join(","), said, "{query}");
        assert_eq!(transform.steps(true).join(","), in_a_link, "{query}");
        // The link does the same as the query. (The format of the file is a claim of its own.)
        assert_eq!(Transform::of_text(in_a_link).steps(false).join(","), said, "{query}");
    }
    // A link an older engine signed.
    let older = Transform::of_text("height:50,width:100,resize:fill,quality:70,format:origin");
    assert_eq!(older.steps(false).join(","), "height:50,width:100,resizing_type:force,quality:70");
    assert_eq!(older.format(), Some("origin"));
}

#[test]
fn an_option_which_is_none_is_refused_in_the_words_of_storage() {
    for (query, said) in [
        ("width=x", "querystring/width must be integer"),
        ("width=", "querystring/width must be integer"),
        ("width=1.5", "querystring/width must be integer"),
        ("width=-1", "querystring/width must be >= 0"),
        ("width=32&width=16", "querystring/width must be integer"),
        ("quality=19", "querystring/quality must be >= 20"),
        ("quality=101", "querystring/quality must be <= 100"),
        ("quality=50.5", "querystring/quality must be integer"),
        ("format=png", "querystring/format must be equal to one of the allowed values"),
        ("format=", "querystring/format must be equal to one of the allowed values"),
        ("resize=COVER", "querystring/resize must be equal to one of the allowed values"),
        ("gravity=x", "querystring/gravity must be equal to one of the allowed values"),
        ("gravity=no&x_offset=x", "querystring/x_offset must be number"),
        ("gravity=fp", "querystring must have required property 'x_offset'"),
        ("gravity=fp&x_offset=0.5", "querystring must have required property 'y_offset'"),
        ("gravity=fp&x_offset=2&y_offset=0", "querystring/x_offset must be <= 1"),
        ("gravity=fp&x_offset=0&y_offset=-1", "querystring/y_offset must be >= 0"),
    ] {
        assert_eq!(of_query(query), Err(said.to_owned()), "{query}");
    }
    assert!(of_query("nope=1&download=a.png").is_ok());
    let without = checks::query("width=1", &checks::SIGNED_PICTURE).unwrap_err().message;
    assert_eq!(without, "querystring must have required property 'token'");
    let link = |transform: Value| {
        let body = json!({ "expiresIn": 60, "transform": transform }).to_string();
        checks::body(body.as_bytes(), Some("application/json"), &checks::LINK).map_err(|error| error.message)
    };
    assert_eq!(link(json!("x")), Err("body/transform must be object".to_owned()));
    assert_eq!(link(Value::Null), Err("body/transform must be object".to_owned()));
    assert_eq!(link(json!({ "width": "x" })), Err("body/transform/width must be integer".to_owned()));
    assert_eq!(link(json!({ "quality": 5 })), Err("body/transform/quality must be >= 20".to_owned()));
    let said = "body/transform must have required property 'x_offset'";
    assert_eq!(link(json!({ "gravity": "fp" })), Err(said.to_owned()));
    assert!(link(json!({ "width": 10, "more": 1 })).is_ok());
}

/// Which format is written : WebP for whoever takes it, unless the format of the file is asked for.
#[test]
fn a_format_goes_by_whoever_asks() {
    let browser = "image/avif,image/webp,image/*;q=0.8";
    for (query, accept, target) in [
        ("width=1", "", Target::Keep),
        ("width=1", browser, Target::Webp),
        ("width=1", "image/png,image/*", Target::Keep),
        ("format=origin", browser, Target::Keep),
        ("format=webp", "", Target::Webp),
        ("format=avif", "", Target::Webp),
    ] {
        assert_eq!(of_query(query).unwrap().options(accept).target, target, "{query} {accept}");
    }
    let cut = of_query("width=10&height=20&gravity=soea&x_offset=3&y_offset=0.5&quality=33").unwrap().options("");
    assert_eq!((cut.max_width, cut.max_height, cut.quality), (Some(10), Some(20), 33));
    assert_eq!((cut.gravity, cut.offset, cut.resize), (Gravity::SouthEast, (3.0, 0.5), Resize::Cover));
    assert!(cut.for_browsers);
    assert_eq!(of_query("width=1&x_offset=3").unwrap().options("").offset, (0.0, 0.0));
}

#[test]
fn a_picture_has_a_tag_of_its_own() {
    let steps = ["width:32".to_owned(), "resizing_type:fit".to_owned()];
    // `createHash('sha1').update(['width:32', 'resizing_type:fit', 'w', ''].join('\0')).digest('base64url').slice(0, 16)`
    assert_eq!(tag_of("\"abc\"", &steps, "w").as_deref(), Some("W/\"abc-IzeoxxQNJ0BDYbks\""));
    assert_ne!(tag_of("\"abc\"", &steps, "w"), tag_of("\"abc\"", &steps, ""));
    assert_ne!(tag_of("\"abc\"", &steps, "w"), tag_of("\"abc\"", &steps[..1], "w"));
    assert_eq!(tag_of("W/\"abc\"", &steps, "w"), tag_of("\"abc\"", &steps, "w"));
    assert_eq!(tag_of("", &steps, "w"), None);
}

/// What nobody asked for goes, then the older ones until there is room.
#[test]
fn pictures_nobody_asks_for_go() {
    let folder = tempfile::tempdir().unwrap();
    let day = Duration::from_secs(24 * 3600);
    let put = |path: &str, bytes: usize, days: u32| {
        let file = folder.path().join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, vec![0; bytes]).unwrap();
        std::fs::File::options()
            .append(true)
            .open(&file)
            .unwrap()
            .set_modified(SystemTime::now() - day * days)
            .unwrap();
        file
    };
    let (new, old) = (put("a/new", 40, 0), put("a/old", 40, 40));
    let (alone, flat) = (put("b/old", 1, 31), put("of an older engine", 1, 50));
    let (used, less) = (put("c/used", 40, 1), put("c/less", 40, 2));
    was_asked_for(&less);
    tidy(folder.path(), KEPT_FOR, 90);
    let there = [&new, &old, &alone, &flat, &used, &less].map(|file| file.exists());
    assert_eq!(there, [true, false, false, false, false, true]);
    assert!(!folder.path().join("b").exists(), "a folder goes with its last picture");
    assert!(folder.path().join("a").exists());
}

/// A project of a scratch database with pictures on, and a public bucket.
async fn project(url: &str) -> (tempfile::TempDir, Arc<Context>, String) {
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(
        own.join("config.toml"),
        format!(
            "[project]\nname = \"render\"\n\n[db]\nurl = \"{url}\"\n\n[storage.image_transformation]\nenabled = true\n"
        ),
    )
    .unwrap();
    let context = Arc::new(Context::of_folder(&own, &|_| None).unwrap());
    let bucket = format!("imgs{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let body = json!({ "id": bucket, "name": bucket, "public": true }).to_string();
    let made = ask(&context, "POST", "/bucket", &[("content-type", "application/json")], body.as_bytes()).await;
    assert_eq!(made.status, 200, "{}", String::from_utf8_lossy(&made.body));
    (folder, context, bucket)
}

/// Asks as the server ; `path` with its query, behind `/storage/v1`.
async fn ask(context: &Arc<Context>, method: &str, path: &str, headers: &[(&str, &str)], body: &[u8]) -> Reply {
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let key = &context.keys.service_role_key;
    let own = [("apikey", key.clone()), ("authorization", format!("Bearer {key}"))];
    let asked = Asked {
        method: method.to_owned(),
        path: format!("/storage/v1{path}"),
        query: query.to_owned(),
        headers: own
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .chain(headers.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())))
            .collect(),
        body: Bytes::copy_from_slice(body),
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    };
    handle(context, &asked, chrono::Utc::now().timestamp()).await
}

fn header<'a>(reply: &'a Reply, name: &str) -> Option<&'a str> {
    reply.headers.iter().find(|(found, _)| found == name).map(|(_, value)| value.as_str())
}

/// A photo of 400 × 200 pixels, as a PNG.
const PHOTO: &[u8] = include_bytes!("testdata/photo.png");

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_picture_is_made_as_the_request_says() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let (_folder, context, bucket) = project(&url).await;
    let file = format!("/object/{bucket}/photo.png");
    let kept = [("content-type", "image/png"), ("cache-control", "max-age=60")];
    let stored = ask(&context, "POST", &file, &kept, PHOTO).await;
    assert_eq!(stored.status, 200, "{}", String::from_utf8_lossy(&stored.body));
    let size = |reply: &Reply| {
        let info = am_images::info(&reply.body).unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&reply.body)));
        (info.format, info.width, info.height)
    };
    let public = format!("/render/image/public/{bucket}/photo.png");
    let get = async |query: &str, headers: &[(&str, &str)]| {
        ask(&context, "GET", &format!("{public}?{query}"), headers, b"").await
    };
    use am_images::Format::{Png, Webp};
    let browser = [("accept", "image/avif,image/webp,*/*")];
    for (query, headers, made) in [
        ("width=100&height=100", &[][..], (Png, 100, 100)),
        ("width=100&height=100&resize=contain", &[], (Png, 100, 50)),
        ("width=80&height=60&resize=fill", &[], (Png, 80, 60)),
        ("width=100", &browser, (Webp, 100, 50)),
        ("width=100&format=origin", &browser, (Png, 100, 50)),
        ("width=9999", &[], (Png, 400, 200)),
        ("", &[], (Png, 400, 200)),
    ] {
        assert_eq!(size(&get(query, headers).await), made, "{query}");
    }
    let whole = get("width=100", &[]).await;
    for (name, value) in [
        ("content-type", Some("image/png")),
        ("cache-control", Some("max-age=60")),
        ("x-transformations", Some("width:100,resizing_type:fit")),
        ("vary", Some("Accept")),
        ("accept-ranges", Some("bytes")),
        ("last-modified", None),
    ] {
        assert_eq!(header(&whole, name), value, "{name}");
    }
    let tag = header(&whole, "etag").unwrap().to_owned();
    // What a browser has already.
    for (headers, status) in [
        (("if-none-match", tag.as_str()), 304),
        (("if-none-match", "*"), 304),
        (("if-none-match", "\"x\""), 200),
        (("if-match", tag.as_str()), 412),
        (("if-match", "*"), 200),
        (("if-unmodified-since", "Thu, 01 Jan 1970 00:00:00 GMT"), 412),
        (("if-modified-since", "Fri, 01 Jan 2100 00:00:00 GMT"), 200),
        (("range", "bytes=0-9"), 200),
    ] {
        assert_eq!(get("width=100", &[headers]).await.status, status, "{headers:?}");
    }
    let known = get("width=100", &[("if-none-match", &tag)]).await;
    assert_eq!(
        (header(&known, "etag"), header(&known, "content-type"), known.body.len()),
        (Some(tag.as_str()), None, 0)
    );
    let head = ask(&context, "HEAD", &format!("{public}?width=100&download=a.png"), &[], b"").await;
    assert_eq!(header(&head, "content-length"), Some(whole.body.len().to_string().as_str()));
    assert_eq!(header(&head, "content-disposition"), Some("attachment; filename=a.png; filename*=UTF-8''a.png"));
    // What is made is kept, and goes with its file.
    let folders = || std::fs::read_dir(root_of(&context).join(".render")).map(Iterator::count).unwrap_or(0);
    assert_eq!(folders(), 1);
    let gone = ask(&context, "DELETE", &file, &[], b"").await;
    assert_eq!(gone.status, 200, "{}", String::from_utf8_lossy(&gone.body));
    assert_eq!(folders(), 0);
    let missing = get("width=100", &[]).await;
    assert_eq!((missing.status, header(&missing, "etag")), (400, None));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_link_says_what_is_done_to_its_picture() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let (_folder, context, bucket) = project(&url).await;
    ask(&context, "POST", &format!("/object/{bucket}/photo.png"), &[("content-type", "image/png")], PHOTO).await;
    let sign = async |transform: Value| {
        let body = json!({ "expiresIn": 60, "transform": transform }).to_string();
        let path = format!("/object/sign/{bucket}/photo.png");
        let signed = ask(&context, "POST", &path, &[("content-type", "application/json")], body.as_bytes()).await;
        let link: Value = serde_json::from_slice(&signed.body).unwrap();
        link["signedURL"].as_str().unwrap_or_else(|| panic!("{link}")).to_owned()
    };
    let link = sign(json!({ "width": 30, "height": 10, "resize": "fill" })).await;
    assert!(link.starts_with(&format!("/render/image/sign/{bucket}/photo.png?token=")), "{link}");
    // (What the address says besides changes nothing.)
    let picture = ask(&context, "GET", &format!("{link}&width=5"), &[], b"").await;
    let info = am_images::info(&picture.body).unwrap();
    assert_eq!((info.width, info.height), (30, 10));
    assert_eq!((header(&picture, "cache-control"), header(&picture, "expires").is_some()), (None, true));
    let origin = sign(json!({ "width": 30, "format": "origin" })).await;
    let picture = ask(&context, "GET", &origin, &[("accept", "image/webp")], b"").await;
    assert_eq!((header(&picture, "content-type"), header(&picture, "vary")), (Some("image/png"), None));
    // Nothing to do : a link to the file as it is.
    for nothing in [json!({}), json!({ "format": "origin" }), json!({ "width": 0 })] {
        assert!(sign(nothing).await.starts_with("/object/sign/"));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_which_is_no_picture_is_refused() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let (_folder, context, bucket) = project(&url).await;
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" onload=\"a()\"><script>a()</script><g/></svg>";
    for (name, kind, encoding, bytes) in [
        ("a.txt", "text/plain", "", &b"one"[..]),
        ("empty.png", "image/png", "", b""),
        ("cut.png", "image/png", "", &PHOTO[..200]),
        ("packed.png", "image/png", "gzip", PHOTO),
        ("a.svg", "image/svg+xml", "", svg.as_bytes()),
    ] {
        let headers = [("content-type", kind), ("content-encoding", encoding)];
        let headers = if encoding.is_empty() { &headers[..1] } else { &headers };
        let stored = ask(&context, "POST", &format!("/object/{bucket}/{name}"), headers, bytes).await;
        assert_eq!(stored.status, 200, "{name} : {}", String::from_utf8_lossy(&stored.body));
    }
    let own = format!("{bucket}-own");
    let body = json!({ "name": own }).to_string();
    ask(&context, "POST", "/bucket", &[("content-type", "application/json")], body.as_bytes()).await;
    ask(&context, "POST", &format!("/object/{own}/a.png"), &[("content-type", "image/png")], PHOTO).await;
    let no_picture = "The source image is invalid or unsupported for rendering";
    for (path, status, said, code) in [
        (format!("{bucket}/a.txt"), "400", no_picture, "InvalidRequest"),
        (format!("{bucket}/empty.png"), "400", no_picture, "InvalidRequest"),
        (format!("{bucket}/cut.png"), "400", no_picture, "InvalidRequest"),
        (format!("{bucket}/packed.png"), "400", "Cannot transform a content-encoded object", "InvalidRequest"),
        (format!("{bucket}/none.png"), "404", "Object not found", "NoSuchKey"),
        ("none/a.png".to_owned(), "404", "Object not found", "NoSuchKey"),
        (format!("{own}/a.png"), "404", "Bucket not found", "NoSuchBucket"),
        (format!("{bucket}/"), "400", "Invalid key: ", "InvalidKey"),
    ] {
        let refused = ask(&context, "GET", &format!("/render/image/public/{path}?width=10"), &[], b"").await;
        let answer: Value = serde_json::from_slice(&refused.body).unwrap();
        let told = (refused.status, answer["statusCode"].as_str(), answer["message"].as_str(), answer["code"].as_str());
        assert_eq!(told, (400, Some(status), Some(said), Some(code)), "{path}");
    }
    let posted = ask(&context, "POST", &format!("/render/image/public/{bucket}/a.png"), &[], b"").await;
    assert_eq!((posted.status, header(&posted, "content-type")), (404, Some("application/json")));
    let picture = ask(&context, "GET", &format!("/render/image/public/{bucket}/a.svg?width=10"), &[], b"").await;
    assert_eq!((picture.status, header(&picture, "content-type")), (200, Some("image/svg+xml")));
    assert_eq!(picture.body, "<svg xmlns=\"http://www.w3.org/2000/svg\"><g/></svg>");
}
