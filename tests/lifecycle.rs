//! Deleting, restoring and erasing reviews, and the cached aggregates that follow them.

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
