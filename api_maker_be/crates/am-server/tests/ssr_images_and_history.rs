//! The images of an SSR website made smaller, and the history git has of its files, from end to end : the server of a
//! new installation, the routes of the admin panel, a repository `git http-backend` serves.
//!
//! - The images of a folder are listed with their pixels ; a trial says what each would become (and gives the bytes of
//!   one for the preview) without writing anything ; a run writes them : a photo made to fit 1920 × 1920 with
//!   MozJPEG, a PNG made a palette without losing a pixel.
//! - An image written as WebP gets its extension, its original goes, and the page and the style sheet which named it
//!   name the new file.
//! - Two commits later, a file has its versions (an image reads as its format, its pixels and its size), a folder
//!   and the whole website too ; a version of a page is put back, and a file removed since comes back.
//!
//! The test needs what such a server needs (`tests/common`), and git on the machine : it does nothing without them.
//!
//! ```sh
//! AM_TEST_MONGODB='mongodb://…/am_test?replicaSet=rs0' AM_TEST_REDIS=127.0.0.1:6391 AM_TEST_SANDBOX_DOCKER=1 \
//!     cargo test -p am-server --test ssr_images_and_history -- --nocapture
//! ```

#![expect(clippy::expect_used, reason = "a test says what it expects")]

use http::Method;
use serde_json::{Value, json};

mod common;

use common::{Installation, Panel, for_the_way, seeded_repository, serve_git, short};

/// A photograph of 2 400 × 1 600 pixels (gradients and grain), as a camera writes it : a JPEG of quality 98.
fn photo_jpeg() -> Vec<u8> {
    let (width, height) = (2400_u32, 1600_u32);
    let mut seed = 7_u64;
    let mut pixels = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            let grain = i64::from((seed >> 59) as u8) - 16;
            let value = |base: u32| (i64::from(base) + grain).clamp(0, 255) as u8;
            pixels.extend([
                value(x * 255 / width),
                value(y * 255 / height),
                value((x + y) * 127 / (width + height) + 64),
            ]);
        }
    }
    let png = png_of(width, height, png::ColorType::Rgb, &pixels);
    let options = am_images::Options { target: am_images::Target::Jpeg, quality: 98, ..am_images::Options::default() };
    am_images::compress(&png, &options).expect("a JPEG").bytes
}

/// A logo of four flat colours with an alpha channel nobody needs, written as fast as PNG writes : large for what it
/// holds.
fn logo_png() -> Vec<u8> {
    let (width, height) = (480_u32, 320_u32);
    let colors = [[230, 57, 70, 255], [241, 250, 238, 255], [69, 123, 157, 255], [29, 53, 87, 255]];
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            pixels.extend(colors[((x / 24 + y / 16) % 4) as usize]);
        }
    }
    png_of(width, height, png::ColorType::Rgba, &pixels)
}

fn png_of(width: u32, height: u32, color: png::ColorType, pixels: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(color);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().expect("a header");
        writer.write_image_data(pixels).expect("the pixels");
    }
    out
}

/// The answer of a route of the SSR Websites page, which has to succeed.
async fn ssr(panel: &Panel, api_path: &str, name: &str, body: &Value) -> Value {
    panel.data(Method::POST, &format!("/api/sites/ssr/{api_path}/{name}"), Some(body)).await
}

/// The status and the whole answer of a route of the page.
async fn ssr_asked(panel: &Panel, api_path: &str, name: &str, body: &Value) -> (u16, Value) {
    panel.ask(Method::POST, &format!("/api/sites/ssr/{api_path}/{name}"), Some(body)).await
}

/// The size a file of the website lists, `None` when it has no such file.
async fn size_of(panel: &Panel, api_path: &str, website: &Value, path: &str) -> Option<i64> {
    let got = ssr(panel, api_path, "get", &json!({ "website": website })).await;
    got["files"].as_array()?.iter().find(|file| file["path"] == json!(path)).and_then(|file| file["size"].as_i64())
}

async fn text_of(panel: &Panel, api_path: &str, website: &Value, path: &str) -> String {
    let file = ssr(panel, api_path, "file", &json!({ "website": website, "path": path })).await;
    file["content"].as_str().expect("a text").to_owned()
}

/// The result of an image in an answer of `compress-images`.
fn result_of<'a>(answer: &'a Value, path: &str) -> &'a Value {
    answer["results"]
        .as_array()
        .and_then(|results| results.iter().find(|result| result["path"] == json!(path)))
        .unwrap_or_else(|| panic!("no result for {path} : {}", short(answer)))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn images_are_made_smaller_and_the_files_have_a_history() {
    let Some(mut installation) = Installation::start("ssr_images", &[]).await else { return };
    let served = seeded_repository(installation.folder.path());
    let git_port = serve_git(served).await;
    let admin = installation.first_admin().await;
    let panel = &installation.panel;
    let user = admin["_id"].as_str().expect("an id").to_owned();
    let api_path = admin["apiPath"].as_str().expect("a path").to_owned();
    let api_path = api_path.as_str();

    // A website, two images, and the texts which name the logo.
    let made =
        ssr(panel, api_path, "create", &json!({ "name": "gallery", "title": "Gallery", "template": "blank" })).await;
    let website = made["_id"].clone();
    let photo = photo_jpeg();
    let logo = logo_png();
    for (path, bytes) in [("public/img/photo.jpg", &photo), ("public/img/logo.png", &logo)] {
        let body = json!({ "website": website, "path": path, "base64": am_value::base64::encode(bytes) });
        ssr(panel, api_path, "save-file", &body).await;
    }
    let page = "export default () => <main><img src={asset('/img/logo.png')} alt=\"\" /><img src=\"/img/photo.jpg\" alt=\"\" /></main>;\n";
    let style = "header { background: url(img/logo.png) no-repeat; }\n";
    for (path, text) in [("pages/index.tsx", page), ("public/styles.css", style)] {
        ssr(panel, api_path, "save-file", &json!({ "website": website, "path": path, "content": text })).await;
    }

    // The images of the folder, with their pixels.
    let listed = ssr(panel, api_path, "images", &json!({ "website": website, "folder": "public" })).await;
    assert_eq!(listed["total"], json!(2), "{}", short(&listed));
    let photo_listed = listed["images"]
        .as_array()
        .expect("images")
        .iter()
        .find(|image| image["path"] == json!("public/img/photo.jpg"))
        .expect("the photo");
    assert_eq!(
        (&photo_listed["format"], &photo_listed["width"], &photo_listed["height"]),
        (&json!("JPEG"), &json!(2400), &json!(1600))
    );
    let shallow =
        ssr(panel, api_path, "images", &json!({ "website": website, "folder": "public", "recursive": false })).await;
    assert_eq!(shallow["total"], json!(0), "the images are in public/img");

    // A trial : what the photo would become, its bytes for the preview, nothing written.
    let defaults = json!({});
    let trial = ssr(panel, api_path, "compress-images", &json!({ "website": website, "paths": ["public/img/photo.jpg"], "options": defaults, "dryRun": true, "preview": true })).await;
    let tried = result_of(&trial, "public/img/photo.jpg");
    assert_eq!(tried["status"], json!("compressed"), "{}", short(&trial));
    assert_eq!(
        (&tried["newWidth"], &tried["newHeight"], &tried["written"]),
        (&json!(1920), &json!(1280), &json!(false))
    );
    let previewed = am_value::base64::decode_like_node(tried["preview"].as_str().expect("the bytes of the preview"));
    assert_eq!(am_images::info(&previewed).expect("a JPEG").width, 1920);
    assert_eq!(
        size_of(panel, api_path, &website, "public/img/photo.jpg").await,
        Some(photo.len() as i64),
        "nothing written"
    );

    // The run : both written in their formats, smaller.
    let run = ssr(
        panel,
        api_path,
        "compress-images",
        &json!({ "website": website, "paths": ["public/img/photo.jpg", "public/img/logo.png"], "options": defaults }),
    )
    .await;
    for path in ["public/img/photo.jpg", "public/img/logo.png"] {
        let result = result_of(&run, path);
        assert_eq!(
            (&result["status"], &result["written"], &result["newPath"]),
            (&json!("compressed"), &json!(true), &json!(path)),
            "{}",
            short(&run)
        );
        let size = size_of(panel, api_path, &website, path).await.expect("still there");
        assert_eq!(Some(size), result["after"].as_i64());
        assert!(size < result["before"].as_i64().expect("a size"), "{path} is smaller");
    }
    assert_eq!(result_of(&run, "public/img/photo.jpg")["cached"], json!(true), "the trial made it already");
    assert_eq!(result_of(&run, "public/img/logo.png")["lossless"], json!(true));
    let listed = ssr(panel, api_path, "images", &json!({ "website": website, "folder": "public/img/photo.jpg" })).await;
    assert_eq!((&listed["images"][0]["width"], &listed["images"][0]["height"]), (&json!(1920), &json!(1280)));

    // Once more : nothing to gain, nothing written.
    let again = ssr(
        panel,
        api_path,
        "compress-images",
        &json!({ "website": website, "paths": ["public/img/logo.png"], "options": defaults }),
    )
    .await;
    assert_eq!(result_of(&again, "public/img/logo.png")["status"], json!("kept"), "{}", short(&again));

    // A new image of the photo, 800 px wide as WebP : the extension of its format, the original as it was.
    let photo_size = size_of(panel, api_path, &website, "public/img/photo.jpg").await;
    let thumb = json!({ "maxWidth": 800, "maxHeight": 0, "format": "webp" });
    let new_file = |dry_run: bool| json!({ "website": website, "paths": ["public/img/photo.jpg"], "options": thumb, "saveAs": "public/thumbs/photo-800.png", "dryRun": dry_run });
    let tried = ssr(panel, api_path, "compress-images", &new_file(true)).await;
    let tried = result_of(&tried, "public/img/photo.jpg");
    assert_eq!((&tried["newPath"], &tried["written"]), (&json!("public/thumbs/photo-800.webp"), &json!(false)));
    assert_eq!(size_of(panel, api_path, &website, "public/thumbs/photo-800.webp").await, None, "a trial");
    let saved = ssr(panel, api_path, "compress-images", &new_file(false)).await;
    let made = result_of(&saved, "public/img/photo.jpg");
    assert_eq!(
        (&made["status"], &made["written"], &made["newPath"]),
        (&json!("compressed"), &json!(true), &json!("public/thumbs/photo-800.webp")),
        "{}",
        short(&saved)
    );
    assert_eq!((&made["newFormat"], &made["newWidth"], &made["newHeight"]), (&json!("WebP"), &json!(800), &json!(533)));
    assert_eq!((&saved["removed"], &saved["references"]), (&json!(0), &json!([])));
    assert_eq!(size_of(panel, api_path, &website, "public/thumbs/photo-800.webp").await, made["after"].as_i64());
    assert_eq!(size_of(panel, api_path, &website, "public/img/photo.jpg").await, photo_size, "the original stays");
    // Its path is taken now : nothing is written over.
    let taken = ssr(panel, api_path, "compress-images", &new_file(false)).await;
    let taken = result_of(&taken, "public/img/photo.jpg");
    assert_eq!((&taken["status"], &taken["written"]), (&json!("skipped"), &json!(false)));
    assert!(taken["reason"].as_str().is_some_and(|reason| reason.contains("is there already")), "{taken}");
    let (status, _) = ssr_asked(
        panel,
        api_path,
        "compress-images",
        &json!({ "website": website, "paths": ["public/img/photo.jpg"], "saveAs": "public/img/photo.jpg" }),
    )
    .await;
    assert_eq!(status, 400, "the image itself");

    // As WebP : a new extension, the original gone, the texts which named it name the new one.
    let as_webp = json!({ "format": "webp" });
    let converted = ssr(
        panel,
        api_path,
        "compress-images",
        &json!({ "website": website, "paths": ["public/img/logo.png"], "options": as_webp }),
    )
    .await;
    let logo_result = result_of(&converted, "public/img/logo.png");
    assert_eq!(
        (&logo_result["newPath"], &logo_result["newFormat"]),
        (&json!("public/img/logo.webp"), &json!("WebP")),
        "{}",
        short(&converted)
    );
    assert_eq!(converted["removed"], json!(1));
    assert_eq!(size_of(panel, api_path, &website, "public/img/logo.png").await, None);
    assert!(size_of(panel, api_path, &website, "public/img/logo.webp").await.is_some());
    let mut references: Vec<String> = converted["references"]
        .as_array()
        .expect("references")
        .iter()
        .map(|one| one["path"].as_str().unwrap_or_default().to_owned())
        .collect();
    references.sort();
    assert_eq!(references, ["pages/index.tsx", "public/styles.css"]);
    assert!(text_of(panel, api_path, &website, "pages/index.tsx").await.contains("asset('/img/logo.webp')"));
    assert_eq!(
        text_of(panel, api_path, &website, "public/styles.css").await,
        "header { background: url(img/logo.webp) no-repeat; }\n"
    );
    let got = ssr(panel, api_path, "get", &json!({ "website": website })).await;
    assert_eq!(got["problems"], json!([]), "the page still compiles");

    // What is not made smaller says why ; a request names its images.
    let refused = ssr(
        panel,
        api_path,
        "compress-images",
        &json!({ "website": website, "paths": ["public/styles.css", "public/none.png"], "options": defaults }),
    )
    .await;
    assert_eq!(result_of(&refused, "public/styles.css")["status"], json!("skipped"));
    assert_eq!(result_of(&refused, "public/none.png")["status"], json!("failed"));
    let (status, _) = ssr_asked(panel, api_path, "compress-images", &json!({ "website": website, "paths": [] })).await;
    assert_eq!(status, 400);

    // Without a repository, the history is what the website has now.
    let alone = ssr(panel, api_path, "file-history", &json!({ "website": website, "path": "pages/index.tsx" })).await;
    assert_eq!((&alone["isGitConfigured"], &alone["versions"]), (&json!(false), &json!([])));
    assert!(alone["currentContents"]["pages/index.tsx"].as_str().is_some_and(|text| text.contains("logo.webp")));

    // Two commits : the page changes between them.
    let url = format!("http://tester:secret@127.0.0.1:{git_port}/account.git");
    let git_of_user = json!({ "gitUrlWithCredentials": for_the_way(&url), "gitBranch": "main", "gitCommitUserEmail": "committer@example.com" });
    panel.data(Method::PUT, &format!("/api/sites/users/{user}"), Some(&git_of_user)).await;
    let (status, first) = panel
        .git(api_path, "commit-changes-to-branch", &json!({ "commitMessage": "the gallery", "commitItems": [] }))
        .await;
    assert!(status == 200 && first["data"]["ok"] == json!(true), "{}", short(&first));
    let second_page = page.replace("<main>", "<main class=\"wide\">");
    ssr(
        panel,
        api_path,
        "save-file",
        &json!({ "website": website, "path": "pages/index.tsx", "content": second_page }),
    )
    .await;
    let (status, second) = panel
        .git(api_path, "commit-changes-to-branch", &json!({ "commitMessage": "a wide page", "commitItems": [] }))
        .await;
    assert!(status == 200 && second["data"]["ok"] == json!(true), "{}", short(&second));

    // The page : two versions, newest first, the newest what the website has.
    let history = ssr(panel, api_path, "file-history", &json!({ "website": website, "path": "pages/index.tsx" })).await;
    let versions = history["versions"].as_array().expect("versions");
    assert_eq!(
        versions.iter().map(|version| version["message"].clone()).collect::<Vec<_>>(),
        [json!("a wide page"), json!("the gallery")],
        "{}",
        short(&history)
    );
    assert_eq!(history["hasUncommittedChanges"], json!(false));
    assert_eq!(history["files"][0]["path"], json!("pages/index.tsx"));
    assert_eq!(
        versions[1]["contents"]["pages/index.tsx"].as_str(),
        Some(page.replace("logo.png", "logo.webp").as_str())
    );

    // An image reads as what it is.
    let image =
        ssr(panel, api_path, "file-history", &json!({ "website": website, "path": "public/img/photo.jpg" })).await;
    let said = image["versions"][0]["contents"]["public/img/photo.jpg"].as_str().expect("what the image is");
    assert!(said.starts_with("JPEG image, 1920 × 1280 pixels"), "{said}");

    // A folder, and the whole website with what it is.
    let folder = ssr(panel, api_path, "file-history", &json!({ "website": website, "path": "public/img" })).await;
    let tabs: Vec<&str> =
        folder["files"].as_array().expect("files").iter().filter_map(|file| file["path"].as_str()).collect();
    assert_eq!(tabs, ["public/img/logo.webp", "public/img/photo.jpg"]);
    let whole = ssr(panel, api_path, "file-history", &json!({ "website": website, "path": "" })).await;
    assert_eq!(whole["files"][0]["path"], json!("website.yaml"));
    assert!(whole["currentContents"]["website.yaml"].as_str().is_some_and(|yaml| yaml.contains("Gallery")));

    // A change not committed, then the page put back as the first commit has it.
    ssr(
        panel,
        api_path,
        "save-file",
        &json!({ "website": website, "path": "pages/index.tsx", "content": "export default () => <p>draft</p>;\n" }),
    )
    .await;
    let changed = ssr(panel, api_path, "file-history", &json!({ "website": website, "path": "pages/index.tsx" })).await;
    assert_eq!(changed["hasUncommittedChanges"], json!(true));
    let oldest = versions[1]["oid"].clone();
    let reverted =
        ssr(panel, api_path, "revert-file", &json!({ "website": website, "path": "pages/index.tsx", "oid": oldest }))
            .await;
    assert_eq!(text_of(panel, api_path, &website, "pages/index.tsx").await, page.replace("logo.png", "logo.webp"));
    assert_eq!(reverted["hasUncommittedChanges"], json!(true), "the newest commit has the wide page");

    // A file removed comes back from the branch.
    ssr(panel, api_path, "remove-file", &json!({ "website": website, "path": "public/img/photo.jpg" })).await;
    let gone =
        ssr(panel, api_path, "file-history", &json!({ "website": website, "path": "public/img/photo.jpg" })).await;
    assert_eq!(gone["currentContents"], json!({}));
    let newest = gone["versions"][0]["oid"].clone();
    ssr(panel, api_path, "revert-file", &json!({ "website": website, "path": "public/img/photo.jpg", "oid": newest }))
        .await;
    let back = size_of(panel, api_path, &website, "public/img/photo.jpg").await.expect("back");
    assert_eq!(Some(back), result_of(&run, "public/img/photo.jpg")["after"].as_i64(), "as it was committed");

    installation.end().await;
}
