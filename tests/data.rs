//! The data structs' wire shapes, the statuses and the error statuses.

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use laravel::testing::prelude::*;
use reviews_for_rust_laravel::data::PendingPhoto;
use reviews_for_rust_laravel::{
    Distribution, Meta, ModerationDecision, ModerationOutcome, NullModerator, ReviewModerator, ReviewStatus,
    ReviewSubmission, ReviewsError,
};
use serde_json::json;

#[test]
fn meta_reads_php_objects_lists_and_null() -> serde_json::Result<()> {
    let meta: Meta = serde_json::from_str(r#"{"a":1,"b":"x"}"#)?;
    assert!(meta.has("a") && !meta.has("c") && !meta.is_empty());
    assert_eq!(meta.get("b"), Some(&json!("x")));
    assert_eq!(serde_json::to_string(&meta)?, r#"{"a":1,"b":"x"}"#);
    let list: Meta = serde_json::from_str(r#"["x","y"]"#)?;
    assert_eq!(list.get("1"), Some(&json!("y")));
    let empty: Meta = serde_json::from_str("[]")?;
    assert!(empty.is_empty());
    assert_eq!(serde_json::to_string(&empty)?, "[]");
    let null: Meta = serde_json::from_str("null")?;
    assert!(null.is_empty());
    assert!(serde_json::from_str::<Meta>("7").is_err());
    Ok(())
}

#[test]
fn the_distribution_runs_high_to_low() -> serde_json::Result<()> {
    let distribution = Distribution([(1, 2), (5, 1), (3, 0)].into_iter().collect());
    assert_eq!(serde_json::to_string(&distribution)?, r#"{"5":1,"3":0,"1":2}"#);
    assert_eq!(distribution.get(4), 0);
    assert_eq!(serde_json::to_string(&Distribution::default())?, "[]");
    Ok(())
}

#[test]
fn photos_debug_without_their_bytes() {
    let photo = PendingPhoto::Bytes {
        bytes: vec![1, 2, 3],
        name: "a.jpg".to_owned(),
    };
    let printed = format!("{photo:?}");
    assert!(
        printed.contains("a.jpg") && printed.contains('3') && !printed.contains("[1, 2, 3]"),
        "{printed}"
    );
    for photo in [
        PendingPhoto::Path("/tmp/a.jpg".into()),
        PendingPhoto::Url("https://example.com/a.jpg".to_owned()),
        PendingPhoto::Disk {
            path: "a.jpg".to_owned(),
            disk: None,
        },
        PendingPhoto::Draft("token".to_owned()),
    ] {
        let printed = format!("{photo:?}");
        assert!(!printed.contains("token") || printed.contains("Disk"), "{printed}");
    }
}

#[test]
fn statuses_and_decisions_read_as_php_writes_them() {
    assert_eq!(ReviewStatus::default(), ReviewStatus::Pending);
    assert_eq!(ReviewStatus::Approved.to_string(), "approved");
    assert_eq!(ReviewStatus::Rejected.as_str(), "rejected");
    assert_eq!(serde_json::to_value(ReviewStatus::Pending).ok(), Some(json!("pending")));
    assert_eq!(ModerationOutcome::approve().decision, ModerationDecision::Approve);
    assert_eq!(
        ModerationOutcome::reject(Some("No".to_owned())).reason.as_deref(),
        Some("No")
    );
}

#[laravel::test(app = common::create)]
async fn the_null_moderator_leaves_the_status_to_the_settings(app: Application) {
    let _ = &app;
    let outcome = NullModerator.moderate(&ReviewSubmission::text(Some("t"), None)).await;
    assert_eq!(outcome.decision, ModerationDecision::Pending);
    assert_eq!(laravel::Error::from(ReviewsError::Empty).status().as_u16(), 422);
    assert_eq!(laravel::Error::from(ReviewsError::Duplicate).status().as_u16(), 409);
    assert_eq!(
        laravel::Error::from(ReviewsError::PhotosDisabled).status().as_u16(),
        422
    );
    assert_eq!(
        ReviewsError::TooManyPhotos { max: 1 }.to_string(),
        "A review may have at most 1 photo."
    );
    assert_eq!(
        ReviewsError::TooManyPhotos { max: 3 }.to_string(),
        "A review may have at most 3 photos."
    );
    let lifted = ReviewsError::lift(laravel::Error::from(ReviewsError::Duplicate));
    assert!(matches!(lifted, ReviewsError::Duplicate));
    assert!(lifted.media().is_none());
    let framework = ReviewsError::lift(laravel::Error::msg("boom"));
    assert!(matches!(framework, ReviewsError::Framework(_)));
    assert_eq!(laravel::Error::from(framework).status().as_u16(), 500);
}
