//! Responses, the swappable reference renderer, the fake, the moderators and the orderings.

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use std::sync::Arc;

use laravel::testing::prelude::*;
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RenderReference};
use reviews_for_rust_laravel::{
    AUTHOR_ROLE, CanVoteOnReviews, ModerationDecision, NewReview, REVIEWABLE_ROLE, Recorded, Review, ReviewChanges,
    ReviewQuery, ReviewResource, ReviewsApi, ReviewsError, ReviewsFake, WordListModerator, about,
};
use serde_json::{Value, json};

use common::r;

struct Cards;

#[async_trait]
impl RenderReference for Cards {
    async fn render(&self, role: &str, references: &[ModelRef]) -> laravel::Result<Vec<Value>> {
        Ok(references
            .iter()
            .map(|reference| json!({ "id": reference.id, "role": role, "name": "Ada" }))
            .collect())
    }
}

#[laravel::test(app = common::create)]
async fn resources_carry_no_class_names(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (catalog, ada) = (common::catalog().await?, common::member().await?);
    let review = about(r(&catalog)).by(r(&ada)).rating(4).title("Good").create().await?;
    let response = review.respond(&r(&ada), "Thanks", None).await?;
    let resource = serde_json::to_value(ReviewResource::with_responses(&review).await?)?;
    testing_for_rust_laravel::json::assert_no_class_names(&resource);
    assert_eq!(resource["author"], json!({ "id": ada.id, "type": "Member" }));
    assert_eq!(resource["reviewable"], json!({ "id": catalog.id, "type": "Catalog" }));
    assert_eq!(resource["responses"][0]["id"], response.id);
    assert_eq!(resource["photos"], json!([]));
    let plain = serde_json::to_value(ReviewResource::new(&review).await?)?;
    assert!(plain.get("responses").is_none(), "responses only when asked for");
    let many = ReviewResource::collection(&[review.clone(), response]).await?;
    assert_eq!(many.len(), 2);
    assert_eq!(many[1].parent_id, Some(review.id));
    assert_eq!(ReviewResource::collection(&[]).await?, Vec::new());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_reference_renderer_can_be_swapped(app: Application) -> laravel::Result<()> {
    app.swap_as(Arc::new(Cards) as Arc<dyn RenderReference>);
    let (catalog, ada) = (common::catalog().await?, common::member().await?);
    let review = about(r(&catalog)).by(r(&ada)).rating(4).create().await?;
    let resource = serde_json::to_value(ReviewResource::new(&review).await?)?;
    assert_eq!(
        resource["author"],
        json!({ "id": ada.id, "role": AUTHOR_ROLE, "name": "Ada" })
    );
    assert_eq!(resource["reviewable"]["role"], REVIEWABLE_ROLE);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_fake_records_what_changed(app: Application) -> laravel::Result<()> {
    let fake = Arc::new(ReviewsFake::new());
    app.swap_as(fake.clone() as Arc<dyn ReviewsApi>);
    fake.assert_nothing_reviewed();
    let (catalog, ada) = (common::catalog().await?, common::member().await?);
    let voter = common::voter().await?;
    let review = about(r(&catalog)).by(r(&ada)).rating(5).create().await?;
    fake.assert_created();
    fake.assert_created_matching(|review, _| review.rating == Some(5));
    let api: &dyn ReviewsApi = fake.as_ref();
    let approved = api.approve(&review).await?;
    api.approve(&approved).await?;
    assert_eq!(fake.recorded(Recorded::Approved).len(), 1, "a no-op isn't recorded");
    let edited = api
        .update(&approved, ReviewChanges::new().title("New").verified(true))
        .await?;
    fake.assert_recorded(Recorded::Updated);
    fake.assert_recorded(Recorded::Verified);
    api.unverify(&edited).await?;
    api.verify(&edited).await?;
    fake.assert_recorded(Recorded::Unverified);
    let rejected = api.reject(&edited, Some("No".to_owned())).await?;
    fake.assert_recorded(Recorded::Rejected);
    api.respond(&rejected, &r(&ada), "Sorry".to_owned(), None).await?;
    fake.assert_recorded_matching(Recorded::Responded, |_, party| party == Some(&ModelRef::of(&rejected)));
    voter.vote_on(&rejected, true).await?;
    fake.assert_recorded_matching(Recorded::Voted, |_, party| party == Some(&r(&voter)));
    fake.assert_not_recorded(Recorded::VoteRemoved);
    assert!(voter.remove_vote_from(&rejected).await?);
    assert!(!voter.remove_vote_from(&rejected).await?);
    assert_eq!(fake.recorded(Recorded::VoteRemoved).len(), 1);
    let trashed = api.delete(&rejected).await?;
    let restored = api.restore(&trashed).await?;
    api.force_delete(&restored).await?;
    for kind in [Recorded::Deleted, Recorded::Restored, Recorded::ForceDeleted] {
        fake.assert_recorded(kind);
    }
    assert!(api.recount(&r(&catalog)).await?);
    assert!(!api.recount(&r(&ada)).await?);
    assert_eq!(api.recount_all("Catalog").await?, Some(1));
    let refused = api.create(NewReview::new(r(&catalog), r(&ada)).rating(9)).await;
    assert!(matches!(refused, Err(ReviewsError::InvalidRating { .. })));
    assert_eq!(fake.recorded(Recorded::Created).len(), 1, "a failure isn't recorded");
    Ok(())
}

#[laravel::test(app = common::create)]
#[should_panic(expected = "Approved")]
async fn the_fake_fails_on_a_missing_call(app: Application) {
    tokio::task::yield_now().await;
    let fake = Arc::new(ReviewsFake::new());
    app.swap_as(fake.clone() as Arc<dyn ReviewsApi>);
    fake.assert_recorded(Recorded::Approved);
}

#[test]
fn the_word_list_matches_whole_words_and_phrases() {
    let moderator = WordListModerator::new(["Rip Off", "bad", "ščť"]);
    let check = |title: Option<&str>, content: Option<&str>| moderator.decide(title, content).decision;
    assert_eq!(check(None, Some("What a RIP   off!")), ModerationDecision::Reject);
    assert_eq!(
        check(Some("Badly made"), None),
        ModerationDecision::Pending,
        "whole words only"
    );
    assert_eq!(check(Some("so bad."), None), ModerationDecision::Reject);
    assert_eq!(
        check(None, Some("ŠČŤ")),
        ModerationDecision::Reject,
        "unicode case folding"
    );
    assert_eq!(check(None, None), ModerationDecision::Pending);
    let empty = WordListModerator::new(Vec::<String>::new());
    assert_eq!(empty.decide(Some("bad"), None).decision, ModerationDecision::Pending);
}

#[laravel::test(app = common::create)]
async fn the_orderings_follow_the_php_twin(app: Application) -> laravel::Result<()> {
    app.travel_to("2026-01-01T00:00:00Z".parse::<laravel::time::Timestamp>()?);
    let (catalog, ada) = (common::catalog().await?, common::member().await?);
    let scope = about(r(&catalog));
    let older = scope.by(r(&ada)).rating(3).approved().create().await?;
    app.travel_to("2026-01-02T00:00:00Z".parse::<laravel::time::Timestamp>()?);
    let pending = scope.by(r(&ada)).rating(2).create().await?;
    let newer = scope.by(r(&ada)).rating(4).approved().create().await?;
    for _ in 0..2 {
        common::voter().await?.vote_on(&older, true).await?;
    }
    common::voter().await?.vote_on(&newer, false).await?;
    let ids = |reviews: Vec<Review>| reviews.into_iter().map(|review| review.id).collect::<Vec<_>>();
    assert_eq!(
        ids(Review::query().latest_first().get().await?),
        [newer.id, older.id, pending.id]
    );
    assert_eq!(ids(Review::query().most_helpful().get().await?)[0], older.id);
    assert_eq!(ids(Review::query().most_helpful().get().await?)[2], newer.id);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_fake_records_a_vote_with_the_new_counts(app: Application) -> laravel::Result<()> {
    let fake = Arc::new(ReviewsFake::new());
    app.swap_as(fake.clone() as Arc<dyn ReviewsApi>);
    let (catalog, ada) = (common::catalog().await?, common::member().await?);
    let voter = common::voter().await?;
    let review = about(r(&catalog)).by(r(&ada)).rating(5).create().await?;
    let api: &dyn ReviewsApi = fake.as_ref();
    api.vote(&review, &r(&voter), true).await?;
    assert_eq!(fake.recorded(Recorded::Voted)[0].review.helpful_count, 1);
    api.remove_vote(&review, &r(&voter)).await?;
    assert_eq!(fake.recorded(Recorded::VoteRemoved)[0].review.helpful_count, 0);
    api.vote(&review, &r(&voter), false).await?;
    assert_eq!(fake.recorded(Recorded::Voted)[1].review.unhelpful_count, 1);
    Ok(())
}
