//! The settings and wiring the application refuses to boot with.

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use package_toolkit_for_rust_laravel::config::ConfigError;
use reviews_for_rust_laravel::{PhotoVisibility, ReviewStatus, ReviewsConfig, ReviewsServiceProvider};

#[laravel::test]
async fn the_defaults_boot() {
    common::create().boot().await.unwrap_or_else(|error| panic!("{error}"));
}

#[laravel::test]
async fn an_invalid_setting_stops_the_boot() {
    for (key, value) in [
        ("REVIEWS_KEY_TYPE", "uuid"),
        ("REVIEWS_MIN_RATING", "-1"),
        ("REVIEWS_MIN_RATING", "abc"),
        ("REVIEWS_MAX_RATING", "256"),
        ("REVIEWS_MAX_RATING", "0"),
        ("REVIEWS_DEFAULT_STATUS", "live"),
        ("REVIEWS_MODERATOR", "openai"),
        ("REVIEWS_PHOTOS_VISIBILITY", "privat"),
        ("REVIEWS_PHOTOS_MAX", "-5"),
        ("REVIEWS_PHOTOS_MAX_FILE_SIZE", "5MB"),
        ("REVIEWS_PHOTOS_RESPONSIVE_WIDTHS", "320,0"),
        ("REVIEWS_PHOTOS_RESPONSIVE_WIDTHS", "320,wide"),
    ] {
        let booted = common::configure().with_env(key, value).create().boot().await;
        assert!(booted.is_err(), "{key}={value} booted");
    }
}

#[laravel::test]
async fn photos_need_reviews_registered_with_the_media_library() {
    let booted = testing_for_rust_laravel::app::configure(common::DIR, ReviewsServiceProvider::new())
        .with_envs(common::environment(&[]))
        .create()
        .boot()
        .await;
    let error = booted.err().map_or_else(String::new, |error| error.to_string());
    assert!(error.contains("MediaLibraryServiceProvider"), "{error}");
    // With photos off, the media library isn't needed.
    testing_for_rust_laravel::app::configure(common::DIR, ReviewsServiceProvider::new())
        .with_envs(common::environment(&[("REVIEWS_PHOTOS_ENABLED", "false")]))
        .create()
        .boot()
        .await
        .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn the_settings_read_outside_an_application() {
    let config = ReviewsConfig::current();
    assert_eq!(config.rating_range().ok(), Some((1, 5)));
    assert_eq!(config.default_status().ok(), Some(ReviewStatus::Pending));
    assert_eq!(config.photo_visibility().ok(), Some(PhotoVisibility::Public));
    assert_eq!(config.photo_limit().ok(), Some(5));
    assert_eq!(config.photo_max_file_size().ok(), Some(5 * 1024 * 1024));
    assert_eq!(config.responsive_widths().ok(), Some(Some(vec![320, 640, 1024])));
    assert_eq!(config.accepted_mime_types().ok().map(|types| types.len()), Some(4));
    assert_eq!(config.photo_bucket(), "photos");
    assert_eq!(config.photo_disk(), None);
    assert_eq!(config.private_photo_disk(), "local");
    assert!(!config.uses_word_list());
    assert!(config.validate().is_ok());
}

#[test]
fn blank_and_listed_settings_read_their_defaults() {
    let config = ReviewsConfig {
        min_rating: " ".to_owned(),
        max_rating: String::new(),
        default_status: "rejected".to_owned(),
        moderator: "word_list".to_owned(),
        banned_words: vec![" spam ".to_owned(), "  ".to_owned()],
        photos_bucket: " ".to_owned(),
        photos_disk: " s3 ".to_owned(),
        photos_private_disk: String::new(),
        photos_visibility: "private".to_owned(),
        photos_responsive_widths: vec![String::new()],
        photos_accepted_mime_types: vec![" ".to_owned()],
        photos_max: String::new(),
        photos_max_file_size: "0".to_owned(),
        ..ReviewsConfig::current()
    };
    assert_eq!(config.rating_range().ok(), Some((1, 5)));
    assert_eq!(config.default_status().ok(), Some(ReviewStatus::Rejected));
    assert!(config.uses_word_list());
    assert_eq!(config.banned_words().ok(), Some(vec!["spam".to_owned()]));
    assert_eq!(config.photo_bucket(), "photos");
    assert_eq!(config.photo_disk().as_deref(), Some("s3"));
    assert_eq!(config.private_photo_disk(), "local");
    assert_eq!(config.photo_visibility().ok(), Some(PhotoVisibility::Private));
    assert_eq!(config.responsive_widths().ok(), Some(None));
    assert_eq!(config.accepted_mime_types().ok(), Some(Vec::new()));
    assert_eq!(config.photo_limit().ok(), Some(5));
    assert_eq!(config.photo_max_file_size().ok(), Some(0));
    let widths = ReviewsConfig {
        photos_responsive_widths: vec!["640".to_owned(), "320".to_owned(), "640".to_owned()],
        ..ReviewsConfig::current()
    };
    assert_eq!(widths.responsive_widths().ok(), Some(Some(vec![640, 320])));
    let bad = ReviewsConfig {
        min_rating: "4".to_owned(),
        max_rating: "3".to_owned(),
        ..ReviewsConfig::current()
    };
    assert!(matches!(bad.rating_range(), Err(ConfigError::Invalid { .. })));
}
