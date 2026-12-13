//! Host embedding contract (ADR 0005): a library host builds the service
//! from configuration text and serves, revalidates and purges variants
//! without an HTTP listener.

use std::fs;
use std::io::Cursor;

use axum::body::to_bytes;
use axum::http::header::{CONTENT_TYPE, ETAG, IF_NONE_MATCH, RETRY_AFTER};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use murklet::Murklet;
use murklet::policy::MurkletConfig;

fn fixture(label: &str) -> (std::path::PathBuf, MurkletConfig) {
    let root = std::env::temp_dir().join(format!("murklet-embed-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let origin = root.join("origin");
    fs::create_dir_all(origin.join("media")).unwrap();
    let image = RgbaImage::from_fn(40, 20, |x, _| {
        Rgba([u8::try_from(x * 6).unwrap(), 90, 160, 255])
    });
    let mut bytes = Vec::new();
    DynamicImage::ImageRgba8(image)
        .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .unwrap();
    fs::write(origin.join("media/harbour.png"), bytes).unwrap();
    let config = MurkletConfig::from_toml_str(&format!(
        r#"
[cache]
dir = "{cache}"

[origins.local]
enabled = true
root = "{origin}"

[limits]
max_target_dimension = 100

[presets.card]
width = 10
height = 10
fit = "cover"
format = "png"

[presets.wide]
width = 20
format = "png"
"#,
        cache = root.join("cache").display(),
        origin = origin.display(),
    ))
    .unwrap();
    (root, config)
}

#[tokio::test]
async fn host_loads_revalidates_and_purges_variants() {
    let (root, config) = fixture("load");
    let murklet = Murklet::from_config(&config).unwrap();
    assert_eq!(murklet.preset_names().collect::<Vec<_>>(), ["card", "wide"]);

    let query = "url=media/harbour.png&preset=card&gravity=fp:0.25:0.5";
    let response = murklet.load(query, &HeaderMap::new()).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[CONTENT_TYPE], "image/png");
    assert_eq!(response.headers()["x-cache"], "MISS");
    let etag = response.headers()[ETAG].clone();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let variant = image::load_from_memory(&body).unwrap();
    assert_eq!((variant.width(), variant.height()), (10, 10));

    let mut conditional = HeaderMap::new();
    conditional.insert(IF_NONE_MATCH, etag);
    let response = murklet.load(query, &conditional).await;
    assert_eq!(response.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(response.headers()["x-cache"], "HIT");

    // A different focal point is a different variant.
    let other = murklet
        .load(
            "url=media/harbour.png&preset=card&gravity=fp:0.75:0.5",
            &HeaderMap::new(),
        )
        .await;
    assert_eq!(other.headers()["x-cache"], "MISS");

    assert!(murklet.purge("media/harbour.png").await.unwrap() >= 2);
    let response = murklet.load(query, &HeaderMap::new()).await;
    assert_eq!(response.headers()["x-cache"], "MISS");
    assert!(murklet.cleanup().await.unwrap() >= 1);

    fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn host_receives_http_errors_as_responses() {
    let (root, config) = fixture("errors");
    let murklet = Murklet::from_config(&config).unwrap();
    for (query, status) in [
        (
            "url=media/harbour.png&preset=missing",
            StatusCode::BAD_REQUEST,
        ),
        ("url=media/harbour.png&w=101", StatusCode::BAD_REQUEST),
        ("url=media/absent.png&preset=card", StatusCode::NOT_FOUND),
        ("url=../secret.png&preset=card", StatusCode::BAD_REQUEST),
        ("preset=card", StatusCode::BAD_REQUEST),
    ] {
        let response = murklet.load(query, &HeaderMap::new()).await;
        assert_eq!(response.status(), status, "{query}");
        assert!(response.headers().get(RETRY_AFTER).is_none());
    }
    let mut accept = HeaderMap::new();
    accept.insert("accept", HeaderValue::from_static("image/webp"));
    let response = murklet
        .load("url=media/harbour.png&preset=wide", &accept)
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn building_reports_typed_errors() {
    let (root, config) = fixture("build");
    fs::remove_dir_all(&root).unwrap();
    match Murklet::from_config(&config) {
        Err(murklet::BuildError::Origin(_)) => {}
        Err(other) => panic!("unexpected error: {other}"),
        Ok(_) => panic!("a missing origin root was accepted"),
    }
}
