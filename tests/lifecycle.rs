//! Deleting, restoring and erasing reviews, and the cached aggregates that follow them.

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use laravel::event;
use laravel::testing::prelude::*;
use reviews_for_rust_laravel::events::{ReviewDeleted, ReviewForceDeleted, ReviewRestored};
use reviews_for_rust_laravel::{CanVoteOnReviews, MaintainsReviewAggregates, Review, ReviewVote, about, reviews};

use common::{Catalog, r};

fn create_cached() -> Application {
    common::create_with(&[("REVIEWS_CACHE_AGGREGATES", "true")])
}

async fn cached(catalog: &Catalog) -> laravel::Result<(i64, Option<f64>)> {
    let stored = Catalog::query().find(catalog.id).await?.expect("stored");
    Ok((stored.reviews_count, stored.stored_average().await?))
}

#[laravel::test(app = create_cached)]
async fn the_aggregates_follow_every_rating_move(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let api = reviews().await?;
    let catalog = common::catalog().await?;
    let scope = about(r(&catalog));
    let five = scope.by(r(&common::member().await?)).rating(5).create().await?;
    assert_eq!(cached(&catalog).await?, (0, None), "pending reviews don't count");
    let five = api.approve(&five).await?;
    assert_eq!(cached(&catalog).await?, (1, Some(5.0)));
    let two = scope
        .by(r(&common::member().await?))
        .rating(2)
        .approved()
        .create()
        .await?;
    assert_eq!(cached(&catalog).await?, (2, Some(3.5)));
    let trashed = api.delete(&two).await?;
    assert!(trashed.trashed());
    assert_eq!(cached(&catalog).await?, (1, Some(5.0)));
    let restored = api.restore(&trashed).await?;
    assert!(!restored.trashed());
    assert_eq!(cached(&catalog).await?, (2, Some(3.5)));
    api.reject(&five, None).await?;
    assert_eq!(cached(&catalog).await?, (1, Some(2.0)));
    api.force_delete(&restored).await?;
    assert_eq!(cached(&catalog).await?, (0, None));
    // A manual recount agrees.
    assert!(catalog.recount_reviews().await?);
    assert_eq!(cached(&catalog).await?, (0, None));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn without_the_switch_only_a_recount_writes(app: Application) -> laravel::Result<()> {
    let catalog = common::catalog().await?;
    about(r(&catalog))
        .by(r(&common::member().await?))
        .rating(4)
        .approved()
        .create()
        .await?;
    assert_eq!(cached(&catalog).await?, (0, None));
    app.command(&format!("reviews:recount {}", "Catalog"))
        .await
        .assert_successful()
        .assert_output_contains("Recounted reviews for 1 [Catalog] record(s).");
    assert_eq!(cached(&catalog).await?, (1, Some(4.0)));
    app.command("reviews:recount Member")
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("[Member] is not a reviewable model");
    // An unregistered subject is no recount.
    assert!(!reviews().await?.recount(&r(&common::member().await?)).await?);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_recount_walks_every_row(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let mut catalogs = Vec::new();
    for _ in 0..105 {
        catalogs.push(common::catalog().await?);
    }
    let last = catalogs.last().expect("created");
    about(r(last))
        .by(r(&common::member().await?))
        .rating(3)
        .approved()
        .create()
        .await?;
    assert_eq!(reviews().await?.recount_all("Catalog").await?, Some(105));
    assert_eq!(cached(last).await?, (1, Some(3.0)));
    assert_eq!(reviews().await?.recount_all("Nothing").await?, None);
    Ok(())
}

/// Q25: `recount_all` skips a trashed subject, as PHP's `reviews:recount` walks `query()` under
/// `SoftDeletes`.
#[laravel::test(app = common::create)]
async fn a_recount_skips_a_trashed_subject(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let kept = common::catalog().await?;
    let trashed = common::catalog().await?;
    for catalog in [&kept, &trashed] {
        about(r(catalog))
            .by(r(&common::member().await?))
            .rating(4)
            .approved()
            .create()
            .await?;
    }
    laravel::db::default_connection()?
        .query(laravel::db::AssertSqlSafe(format!(
            "update catalogs set deleted_at = CURRENT_TIMESTAMP where id = {}",
            trashed.id
        )))
        .statement()
        .await?;
    assert_eq!(reviews().await?.recount_all("Catalog").await?, Some(1));
    assert_eq!(cached(&kept).await?, (1, Some(4.0)));
    assert_eq!(cached(&trashed).await?, (0, None), "the trashed row is left alone");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn deleting_restoring_and_erasing(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let events = event::fake();
    let api = reviews().await?;
    let catalog = common::catalog().await?;
    let review = about(r(&catalog))
        .by(r(&common::member().await?))
        .rating(4)
        .create()
        .await?;
    let response = api
        .respond(&review, &r(&common::member().await?), "Thanks".to_owned(), None)
        .await?;
    common::voter().await?.vote_on(&review, true).await?;
    let trashed = api.delete(&review).await?;
    assert!(
        Review::query()
            .filter(Review::only_trashed())
            .find(review.id)
            .await?
            .is_some()
    );
    assert_eq!(about(r(&catalog)).query()?.count().await?, 0);
    // Restoring a live review is a no-op.
    let restored = api.restore(&trashed).await?;
    api.restore(&restored).await?;
    events.assert_dispatched_times::<ReviewDeleted>(1);
    events.assert_dispatched_times::<ReviewRestored>(1);
    // Erasing takes the responses and the votes with it.
    api.force_delete(&restored).await?;
    assert!(Review::query().find(review.id).await?.is_none());
    assert!(Review::query().find(response.id).await?.is_none());
    assert_eq!(ReviewVote::query().count().await?, 0);
    events.assert_dispatched_times::<ReviewForceDeleted>(1);
    Ok(())
}

/// A cached-aggregate subject on a second connection.
#[laravel::model::model(table = "catalogs", morph = "SecondCatalog", connection = "second")]
pub struct SecondCatalog {
    /// The key.
    pub id: i64,
    /// The cached count.
    #[default]
    pub reviews_count: i64,
}

impl reviews_for_rust_laravel::HasReviews for SecondCatalog {}
impl MaintainsReviewAggregates for SecondCatalog {}
impl package_toolkit_for_rust_laravel::database::SoftDeletable for SecondCatalog {}

fn create_with_second() -> Application {
    common::configure_with(common::provider().aggregates::<SecondCatalog>(), &[]).create()
}

// A2: the recount locks and writes the subject on the subject's own connection.
#[laravel::test(app = create_with_second)]
async fn a_recount_runs_on_the_subject_connection(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let file = std::env::temp_dir().join(format!("reviews-second-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&file);
    laravel::resolve::<laravel::db::DatabaseManager>()
        .await?
        .add_connection(
            "second",
            laravel::config::database::ConnectionConfig::new(format!("sqlite://{}?mode=rwc", file.display())),
        );
    laravel::db::connection("second")?
        .schema()
        .create("catalogs", |table| {
            table.id();
            table.integer("reviews_count").unsigned().default("0");
            table.decimal("reviews_avg", 8, 4).nullable();
        })
        .await?;
    // Same key on both connections, so a write to the wrong one shows.
    let local = common::catalog().await?;
    let second = laravel::model::create!(SecondCatalog {}).await?;
    assert_eq!(local.id, second.id);
    about(r(&second))
        .by(r(&common::member().await?))
        .rating(4)
        .approved()
        .create()
        .await?;
    assert!(second.recount_reviews().await?);
    let stored = SecondCatalog::query().find(second.id).await?.expect("stored");
    assert_eq!(stored.reviews_count, 1);
    assert_eq!(
        cached(&local).await?,
        (0, None),
        "the default connection's row is untouched"
    );
    assert_eq!(reviews().await?.recount_all("SecondCatalog").await?, Some(1));
    let _ = std::fs::remove_file(&file);
    Ok(())
}
