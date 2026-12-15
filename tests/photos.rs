//! Review photos through the media library: limits, private photos, warming and erasure.

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use std::collections::BTreeMap;

use laravel::queue;
use laravel::storage;
use laravel::testing::prelude::*;
use media_library_for_rust_laravel::data::{AddMedia, Visibility};
use media_library_for_rust_laravel::jobs::GenerateVariantsJob;
use media_library_for_rust_laravel::{Media, media_library};
use reviews_for_rust_laravel::{Review, ReviewResource, ReviewsError, about, reviews};

use common::{jpeg, r};

async fn scope() -> laravel::Result<(reviews_for_rust_laravel::ReviewableScope, common::Member)> {
    Ok((about(r(&common::catalog().await?)), common::member().await?))
}

#[laravel::test(app = common::create)]
async fn photos_are_stored_under_the_review(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("public")?;
    let (scope, ada) = scope().await?;
    let review = scope
        .by(r(&ada))
        .rating(5)
        .with_photo(jpeg(400, 300), "a.jpg")
        .with_photo(jpeg(40, 30), "b.jpg")
        .approved()
        .create()
        .await?;
    assert_eq!(review.photo_count().await?, 2);
    assert!(review.has_photos().await?);
    let urls = review.photo_urls("").await?;
    assert_eq!(urls.len(), 2);
    assert!(
        urls.iter().all(|url| url.contains("a.jpg") || url.contains("b.jpg")),
        "{urls:?}"
    );
    assert_eq!(review.first_photo_url("").await?, urls[0]);
    // A declared width that isn't generated falls back to the original; an unknown one fails.
    let photos = review.photos().await?;
    assert_eq!(review.photo_url(&photos[1], "responsive-1024").await?, urls[1]);
    assert!(review.photo_url(&photos[0], "huge").await.is_err());
    assert_ne!(review.photo_srcset(&photos[0]).await?, "");
    let markup = review
        .responsive_photos(&BTreeMap::from([("alt".to_owned(), "Photo".to_owned())]))
        .await?;
    assert!(
        markup
            .iter()
            .all(|tag| tag.starts_with("<img") && tag.contains("alt=\"Photo\"")),
        "{markup:?}"
    );
    let summary = scope.summary().await?;
    assert_eq!((summary.photo_count, summary.reviews_with_photos), (2, 1));
    let resource = serde_json::to_value(ReviewResource::new(&review).await?)?;
    assert_eq!(resource["photos"].as_array().map(Vec::len), Some(2));
    assert_eq!(resource["photos"][0]["url"], urls[0].as_str());
    testing_for_rust_laravel::json::assert_no_class_names(&resource);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_review_without_photos_reads_empty(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("public")?;
    let (scope, ada) = scope().await?;
    let review = scope.by(r(&ada)).rating(5).create().await?;
    assert!(!review.has_photos().await?);
    assert_eq!(review.first_photo_url("").await?, "");
    assert_eq!(review.first_photo_temporary_url("", None).await?, "");
    assert_eq!(review.responsive_photos(&BTreeMap::new()).await?, Vec::<String>::new());
    assert_eq!(Review::photos_bucket(), "photos");
    Ok(())
}

fn create_one_photo() -> Application {
    common::create_with(&[
        ("REVIEWS_PHOTOS_MAX", "1"),
        ("REVIEWS_PHOTOS_ACCEPTED_MIME_TYPES", "image/png"),
    ])
}

#[laravel::test(app = create_one_photo)]
async fn refused_photos_roll_the_review_back(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("public")?;
    let (scope, ada) = scope().await?;
    let two = scope
        .by(r(&ada))
        .rating(5)
        .with_photo(jpeg(4, 4), "a.png")
        .with_photo(jpeg(4, 4), "b.png")
        .create()
        .await;
    assert!(matches!(two, Err(ReviewsError::TooManyPhotos { max: 1 })), "{two:?}");
    let refused = scope
        .by(r(&ada))
        .rating(5)
        .with_photo(jpeg(4, 4), "a.jpg")
        .create()
        .await;
    let error = refused.expect_err("refused");
    assert!(
        matches!(error, ReviewsError::Media(_)) && error.media().is_some(),
        "{error:?}"
    );
    assert_eq!(Review::query().count().await?, 0, "nothing is left half-written");
    assert_eq!(Media::query().count().await?, 0);
    Ok(())
}

fn create_private() -> Application {
    common::create_with(&[("REVIEWS_PHOTOS_VISIBILITY", "private")])
}

#[laravel::test(app = create_private)]
async fn private_photos_get_signed_urls_on_the_private_disk(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("public")?;
    storage::fake("local")?;
    let (scope, ada) = scope().await?;
    let review = scope
        .by(r(&ada))
        .rating(5)
        .with_photo(jpeg(400, 300), "a.jpg")
        .create()
        .await?;
    let photo = review.photos().await?.remove(0);
    assert_eq!(photo.visibility, Visibility::Private);
    assert_eq!(photo.disk, "local");
    let url = review.photo_url(&photo, "").await?;
    assert!(url.contains("signature"), "{url}");
    assert!(review.first_photo_temporary_url("", None).await?.contains("signature"));
    let srcset = review.photo_srcset(&photo).await?;
    assert!(srcset.is_empty() || srcset.contains("signature"), "{srcset}");
    let markup = review.responsive_photos(&BTreeMap::new()).await?;
    assert!(markup[0].contains("signature"), "{markup:?}");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn approval_warms_the_photo_variants(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("public")?;
    let (scope, ada) = scope().await?;
    let review = scope
        .by(r(&ada))
        .rating(5)
        .with_photo(jpeg(400, 300), "a.jpg")
        .create()
        .await?;
    let jobs = queue::fake();
    reviews().await?.approve(&review).await?;
    // Widths up to the original's 400 px only.
    jobs.assert_pushed_where::<GenerateVariantsJob>(|job| job.variant_names == ["responsive-320"]);
    Ok(())
}

fn create_cold() -> Application {
    common::create_with(&[("REVIEWS_PHOTOS_WARM_ON_APPROVAL", "false")])
}

#[laravel::test(app = create_cold)]
async fn warming_can_be_switched_off(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("public")?;
    let (scope, ada) = scope().await?;
    let review = scope
        .by(r(&ada))
        .rating(5)
        .with_photo(jpeg(400, 300), "a.jpg")
        .create()
        .await?;
    let jobs = queue::fake();
    reviews().await?.approve(&review).await?;
    jobs.assert_nothing_pushed();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn photos_come_from_drafts_disks_and_paths(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let disk = storage::fake("public")?;
    let (scope, ada) = scope().await?;
    let draft = media_library()
        .await?
        .add(AddMedia::from_bytes(jpeg(8, 8), "draft.jpg").as_draft())
        .await?;
    disk.put("uploads/disk.jpg", jpeg(8, 8)).await?;
    let file = std::env::temp_dir().join(format!("reviews-{}.jpg", std::process::id()));
    std::fs::write(&file, jpeg(8, 8))?;
    let review = scope
        .by(r(&ada))
        .rating(5)
        .with_draft_photo(draft.draft_token.clone().unwrap_or_default())
        .with_photo_from_disk("uploads/disk.jpg", None)
        .with_photo_from_disk("uploads/disk.jpg", Some("public"))
        .with_photo_from_path(&file)
        .create()
        .await?;
    let _ = std::fs::remove_file(&file);
    assert_eq!(review.photo_count().await?, 4);
    // A refused URL rolls back like any refused photo.
    let remote = scope
        .by(r(&ada))
        .rating(5)
        .with_photo_from_url("http://127.0.0.1/a.jpg")
        .create()
        .await;
    assert!(remote.is_err());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn erasing_a_review_purges_its_photos(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("public")?;
    let (scope, ada) = scope().await?;
    let review = scope
        .by(r(&ada))
        .rating(5)
        .with_photo(jpeg(8, 8), "a.jpg")
        .create()
        .await?;
    reviews().await?.delete(&review).await?;
    assert_eq!(Media::query().count().await?, 1, "a soft delete keeps the photos");
    reviews().await?.force_delete(&review).await?;
    assert_eq!(Media::not_trashed().count().await?, 0);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_media_error_keeps_the_media_librarys_status(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("public")?;
    let (scope, ada) = scope().await?;
    let error = scope
        .by(r(&ada))
        .rating(5)
        .with_draft_photo("no-such-token")
        .create()
        .await
        .expect_err("an unknown draft token");
    assert!(error.media().is_some());
    assert_eq!(laravel::Error::from(error).status().as_u16(), 404);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn erasing_a_review_purges_its_trashed_photos_too(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("public")?;
    let (scope, ada) = scope().await?;
    let review = scope
        .by(r(&ada))
        .rating(5)
        .with_photo(jpeg(8, 8), "a.jpg")
        .with_photo(jpeg(8, 8), "b.jpg")
        .create()
        .await?;
    let photo = Media::query().first().await?.expect("a photo");
    media_library().await?.trash(&photo).await?;
    let original = photo.original_path();
    assert!(storage::disk("public")?.exists(&original).await?);
    reviews().await?.force_delete(&review).await?;
    assert_eq!(Media::query().count().await?, 0, "the trashed photo goes too");
    assert!(!storage::disk("public")?.exists(&original).await?, "and its files");
    Ok(())
}
