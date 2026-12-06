//! Writing, moderating, editing and answering reviews.

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use std::sync::Arc;

use laravel::event;
use laravel::testing::prelude::*;
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use reviews_for_rust_laravel::events::{ReviewApproved, ReviewCreated, ReviewRejected, ReviewUpdated, ReviewVerified};
use reviews_for_rust_laravel::{
    CanReview, HasReviews, Meta, ModerationOutcome, NewReview, Review, ReviewChanges, ReviewModerator, ReviewStatus,
    ReviewSubmission, ReviewsError, about, reviews,
};

use common::{Catalog, Member, r};

async fn pair() -> laravel::Result<(Catalog, Member)> {
    Ok((common::catalog().await?, common::member().await?))
}

#[laravel::test(app = common::create)]
async fn a_review_lands_pending_and_is_announced(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let events = event::fake();
    let (catalog, ada) = pair().await?;
    let review = about(r(&catalog))
        .by(r(&ada))
        .rating(4)
        .content("Nice")
        .create()
        .await?;
    assert_eq!(review.status, ReviewStatus::Pending);
    assert!(review.approved_at.is_none() && review.is_pending() && !review.is_response());
    assert_eq!(review.reviewable(), Some(r(&catalog)));
    assert_eq!(review.author(), Some(r(&ada)));
    events.assert_dispatched_times::<ReviewCreated>(1);
    events.assert_not_dispatched::<ReviewApproved>();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn text_only_reviews_need_text_and_ratings_stay_in_range(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (catalog, ada) = pair().await?;
    let scope = about(r(&catalog));
    let text = scope.by(r(&ada)).content("  words  ").create().await?;
    assert_eq!(text.content.as_deref(), Some("  words  "), "stored as given");
    assert!(matches!(
        scope.by(r(&ada)).content("  ").create().await,
        Err(ReviewsError::Empty)
    ));
    assert!(matches!(scope.by(r(&ada)).create().await, Err(ReviewsError::Empty)));
    assert!(matches!(
        scope.by(r(&ada)).rating(0).create().await,
        Err(ReviewsError::InvalidRating {
            given: 0,
            min: 1,
            max: 5
        })
    ));
    assert!(matches!(
        scope.by(r(&ada)).rating(6).create().await,
        Err(ReviewsError::InvalidRating { .. })
    ));
    Ok(())
}

fn create_custom_scale() -> Application {
    common::create_with(&[("REVIEWS_MIN_RATING", "0"), ("REVIEWS_MAX_RATING", "10")])
}

#[laravel::test(app = create_custom_scale)]
async fn the_rating_scale_is_configurable(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (catalog, ada) = pair().await?;
    let review = about(r(&catalog)).by(r(&ada)).rating(0).create().await?;
    assert_eq!(review.rating, Some(0));
    let ten = about(r(&catalog)).by(r(&ada)).rating(10).create().await?;
    assert_eq!(ten.rating, Some(10));
    Ok(())
}

fn create_auto_approve() -> Application {
    common::create_with(&[("REVIEWS_AUTO_APPROVE", "true")])
}

#[laravel::test(app = create_auto_approve)]
async fn auto_approve_approves_and_announces(app: Application) -> laravel::Result<()> {
    app.travel_to("2026-03-04T05:06:07Z".parse::<laravel::time::Timestamp>()?);
    let events = event::fake();
    let (catalog, ada) = pair().await?;
    let review = about(r(&catalog)).by(r(&ada)).rating(5).create().await?;
    assert!(review.is_approved());
    assert_eq!(
        review.approved_at.map(|at| at.to_string()).as_deref(),
        Some("2026-03-04T05:06:07Z")
    );
    events.assert_dispatched_times::<ReviewApproved>(1);
    // An edit is re-approved without the moderator, keeping the first approval's stamp.
    app.travel_to("2026-03-05T05:06:07Z".parse::<laravel::time::Timestamp>()?);
    let edited = reviews().await?.update(&review, ReviewChanges::new().rating(4)).await?;
    assert!(edited.is_approved());
    assert_eq!(edited.approved_at, review.approved_at);
    events.assert_dispatched_times::<ReviewApproved>(1);
    Ok(())
}

fn create_default_approved() -> Application {
    common::create_with(&[("REVIEWS_DEFAULT_STATUS", "approved")])
}

#[laravel::test(app = create_default_approved)]
async fn an_undecided_review_lands_on_the_default_status(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (catalog, ada) = pair().await?;
    let review = about(r(&catalog)).by(r(&ada)).rating(3).create().await?;
    assert!(review.is_approved() && review.approved_at.is_some());
    Ok(())
}

fn create_word_list() -> Application {
    common::create_with(&[
        ("REVIEWS_MODERATOR", "word_list"),
        ("REVIEWS_BANNED_WORDS", "rip off, spam"),
    ])
}

#[laravel::test(app = create_word_list)]
async fn the_word_list_rejects_with_a_reason(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let events = event::fake();
    let (catalog, ada) = pair().await?;
    let review = about(r(&catalog))
        .by(r(&ada))
        .rating(1)
        .content("What a rip off")
        .meta(Meta::from_pairs([("source", "app")]))
        .create()
        .await?;
    assert!(review.is_rejected());
    assert_eq!(
        review.rejection_reason(),
        Some("This review contains language that is not allowed.")
    );
    assert_eq!(
        review
            .meta
            .as_ref()
            .and_then(|meta| meta.get("source"))
            .and_then(|v| v.as_str()),
        Some("app")
    );
    events.assert_dispatched_where::<ReviewRejected>(|event| event.reason.is_some());
    let clean = about(r(&catalog))
        .by(r(&ada))
        .rating(5)
        .content("Lovely")
        .create()
        .await?;
    assert!(clean.is_pending());
    // An edit that brings a banned word in is rejected too.
    let edited = reviews()
        .await?
        .update(&clean, ReviewChanges::new().content("spam"))
        .await?;
    assert!(edited.is_rejected());
    // A rejected review is not re-moderated by a later edit.
    let again = reviews()
        .await?
        .update(&edited, ReviewChanges::new().content("fine now"))
        .await?;
    assert!(again.is_rejected());
    // Approving drops the reason that no longer stands; emptied meta is stored as `[]`.
    let approved = reviews().await?.approve(&edited).await?;
    assert!(approved.rejection_reason().is_none());
    assert_eq!(approved.meta, Some(Meta::default()));
    assert_eq!(serde_json::to_string(&approved.meta)?, "[]");
    let stored = Review::query().find(approved.id).await?.expect("stored");
    assert_eq!(stored.meta, Some(Meta::default()));
    Ok(())
}

/// A host moderator: approves five stars, rejects one star, leaves the rest.
struct Stars;

#[async_trait]
impl ReviewModerator for Stars {
    async fn moderate(&self, review: &ReviewSubmission) -> ModerationOutcome {
        match review.rating {
            Some(5) => ModerationOutcome::approve(),
            Some(1) => ModerationOutcome::reject(None),
            _ => ModerationOutcome::pending(),
        }
    }
}

fn create_host_moderator() -> Application {
    common::configure()
        .with_services(|app| {
            app.instance_as(Arc::new(Stars) as Arc<dyn ReviewModerator>);
        })
        .create()
}

#[laravel::test(app = create_host_moderator)]
async fn a_host_moderator_replaces_the_bundled_one(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (catalog, ada) = pair().await?;
    let scope = about(r(&catalog));
    assert!(scope.by(r(&ada)).rating(5).create().await?.is_approved());
    let rejected = scope.by(r(&ada)).rating(1).create().await?;
    assert!(rejected.is_rejected() && rejected.meta.is_none());
    assert!(scope.by(r(&ada)).rating(3).create().await?.is_pending());
    // A forced approval skips the moderator.
    assert!(scope.by(r(&ada)).rating(1).approved().create().await?.is_approved());
    Ok(())
}

fn create_one_per_author() -> Application {
    common::create_with(&[("REVIEWS_ONE_PER_AUTHOR", "true")])
}

#[laravel::test(app = create_one_per_author)]
async fn one_review_per_author_per_subject(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (catalog, ada) = pair().await?;
    let other = common::catalog().await?;
    let first = about(r(&catalog)).by(r(&ada)).rating(4).create().await?;
    assert!(matches!(
        about(r(&catalog)).by(r(&ada)).rating(5).create().await,
        Err(ReviewsError::Duplicate)
    ));
    // Another subject, and an owner response on this one, are fine.
    about(r(&other)).by(r(&ada)).rating(5).create().await?;
    reviews()
        .await?
        .respond(&first, &r(&ada), "Thanks".to_owned(), None)
        .await?;
    // A deleted review no longer blocks a new one.
    reviews().await?.delete(&first).await?;
    about(r(&catalog)).by(r(&ada)).rating(2).create().await?;
    // An author type nobody registered can't be locked: refused rather than left racing.
    let stranger = ModelRef::new("Stranger", 1_i64);
    assert!(matches!(
        about(r(&other)).by(stranger).rating(5).create().await,
        Err(ReviewsError::UnregisteredAuthor { ref morph }) if morph == "Stranger"
    ));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn without_the_rule_an_author_may_review_twice(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (catalog, ada) = pair().await?;
    about(r(&catalog)).by(r(&ada)).rating(4).create().await?;
    about(r(&catalog)).by(r(&ada)).rating(5).create().await?;
    assert_eq!(ada.reviews_authored().count().await?, 2);
    assert!(ada.has_reviewed(&r(&catalog)).await?);
    assert_eq!(
        ada.review_for(&r(&catalog)).await?.and_then(|review| review.rating),
        Some(4)
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn string_keys_are_refused(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (catalog, _) = pair().await?;
    let uuid = ModelRef::new("Member", "0190a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b");
    let result = reviews()
        .await?
        .create(NewReview::new(r(&catalog), uuid.clone()).rating(5))
        .await;
    assert!(matches!(result, Err(ReviewsError::UnsupportedKey(ref key)) if key == &uuid));
    assert_eq!(Review::query().filter(Review::authored_by(&uuid)).count().await?, 0);
    assert_eq!(Review::query().filter(Review::about(&uuid)).count().await?, 0);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_canonical_string_key_is_the_integer_and_other_spellings_are_refused(
    app: Application,
) -> laravel::Result<()> {
    let _ = &app;
    let (catalog, ada) = pair().await?;
    let spelled = ModelRef::new("Member", ada.id.to_string());
    let review = reviews()
        .await?
        .create(NewReview::new(r(&catalog), spelled.clone()).rating(5))
        .await?;
    assert_eq!(review.author_id, Some(ada.id));
    assert_eq!(Review::query().filter(Review::authored_by(&spelled)).count().await?, 1);
    for alias in [format!("0{}", ada.id), format!("+{}", ada.id), format!(" {}", ada.id)] {
        let alias = ModelRef::new("Member", alias);
        let result = reviews()
            .await?
            .create(NewReview::new(r(&catalog), alias.clone()).rating(4))
            .await;
        assert!(matches!(result, Err(ReviewsError::UnsupportedKey(ref key)) if key == &alias));
        assert_eq!(Review::query().filter(Review::authored_by(&alias)).count().await?, 0);
    }
    Ok(())
}

#[laravel::test(app = common::create)]
async fn edits_are_re_moderated_and_announced(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (catalog, ada) = pair().await?;
    let api = reviews().await?;
    let review = api
        .approve(
            &about(r(&catalog))
                .by(r(&ada))
                .rating(4)
                .content("Good")
                .create()
                .await?,
        )
        .await?;
    let events = event::fake();
    // Only meta or the flag: no re-moderation.
    let flagged = api
        .update(
            &review,
            ReviewChanges::new()
                .verified(true)
                .meta(Meta::from_pairs([("order", 7)])),
        )
        .await?;
    assert!(flagged.is_approved() && flagged.verified);
    events.assert_dispatched_where::<ReviewVerified>(|event| event.verified);
    // New text: back to pending (the default reset).
    let edited = api.update(&flagged, ReviewChanges::new().title("Still good")).await?;
    assert!(edited.is_pending() && edited.approved_at.is_none());
    events.assert_dispatched_times::<ReviewUpdated>(2);
    // The same values are no change.
    let same = api.update(&edited, ReviewChanges::new().title("Still good")).await?;
    assert!(same.is_pending());
    // Errors: a bad rating, and content that empties a text-only review.
    assert!(matches!(
        api.update(&same, ReviewChanges::new().rating(9)).await,
        Err(ReviewsError::InvalidRating { .. })
    ));
    let text = about(r(&catalog)).by(r(&ada)).content("Words").create().await?;
    assert!(matches!(
        api.update(&text, ReviewChanges::new().content(" ")).await,
        Err(ReviewsError::Empty)
    ));
    Ok(())
}

fn create_keep_status() -> Application {
    common::create_with(&[("REVIEWS_RESET_STATUS_ON_EDIT", "false")])
}

#[laravel::test(app = create_keep_status)]
async fn without_the_reset_an_edit_keeps_its_status(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (catalog, ada) = pair().await?;
    let api = reviews().await?;
    let review = api
        .approve(&about(r(&catalog)).by(r(&ada)).rating(4).create().await?)
        .await?;
    let edited = api.update(&review, ReviewChanges::new().rating(5)).await?;
    assert!(edited.is_approved());
    assert_eq!(edited.approved_at, review.approved_at);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn approve_reject_and_verify_are_idempotent(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (catalog, ada) = pair().await?;
    let api = reviews().await?;
    let review = about(r(&catalog)).by(r(&ada)).rating(4).create().await?;
    let events = event::fake();
    let rejected = api.reject(&review, None).await?;
    assert!(rejected.is_rejected() && rejected.meta.is_none());
    let again = api.reject(&rejected, Some("late".to_owned())).await?;
    assert!(again.rejection_reason().is_none(), "a rejected review is left alone");
    events.assert_dispatched_times::<ReviewRejected>(1);
    let approved = api.approve(&rejected).await?;
    api.approve(&approved).await?;
    events.assert_dispatched_times::<ReviewApproved>(1);
    let verified = approved.mark_verified().await?;
    assert!(verified.verified);
    verified.mark_verified().await?;
    let unverified = verified.mark_unverified().await?;
    assert!(!unverified.verified);
    events.assert_dispatched_times::<ReviewVerified>(2);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn owner_responses_hang_on_their_review(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (catalog, ada) = pair().await?;
    let owner = common::member().await?;
    let review = about(r(&catalog)).by(r(&ada)).rating(4).create().await?;
    let response = review.respond(&r(&owner), "Thanks!", Some("Owner".to_owned())).await?;
    assert!(response.is_response() && response.is_approved() && response.rating.is_none());
    assert_eq!(response.parent_id, Some(review.id));
    assert_eq!(response.reviewable(), Some(r(&catalog)));
    assert_eq!(response.parent().await?.map(|parent| parent.id), Some(review.id));
    assert!(review.parent().await?.is_none());
    assert_eq!(review.responses_of().await?.len(), 1);
    // Responses never count as reviews of the subject, nor re-moderate on edit.
    assert_eq!(about(r(&catalog)).query()?.count().await?, 1);
    let edited = reviews()
        .await?
        .update(&response, ReviewChanges::new().content("Thank you!"))
        .await?;
    assert!(edited.is_approved());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_scopes_narrow_reviews(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (catalog, ada) = pair().await?;
    let api = reviews().await?;
    let scope = about(r(&catalog));
    let five = api
        .approve(&scope.by(r(&ada)).rating(5).verified().create().await?)
        .await?;
    let two = scope.by(r(&ada)).rating(2).create().await?;
    let text = api
        .reject(&scope.by(r(&ada)).content("Hm").create().await?, None)
        .await?;
    api.respond(&five, &r(&ada), "Thanks".to_owned(), None).await?;
    let count = |condition| async move { Review::query().filter(condition).count().await };
    assert_eq!(count(Review::approved()).await?, 2, "the response is approved too");
    assert_eq!(count(Review::pending()).await?, 1);
    assert_eq!(count(Review::rejected()).await?, 1);
    assert_eq!(count(Review::rated()).await?, 2);
    assert_eq!(count(Review::with_rating_of(2)).await?, 1);
    assert_eq!(count(Review::min_rating(3)).await?, 1);
    assert_eq!(count(Review::only_verified()).await?, 1);
    assert_eq!(count(Review::only_unverified()).await?, 3);
    assert_eq!(count(Review::top_level()).await?, 3);
    assert_eq!(count(Review::responses()).await?, 1);
    assert_eq!(count(Review::answering(five.id)).await?, 1);
    let _ = (two, text);
    assert_eq!(catalog.reviews().count().await?, 4);
    assert_eq!(catalog.top_level_reviews().count().await?, 3);
    assert_eq!(catalog.approved_reviews().count().await?, 1);
    assert_eq!(catalog.review_count().await?, 3);
    assert_eq!(catalog.approved_review_count().await?, 1);
    assert_eq!(catalog.average_rating().await?, Some(5.0));
    assert_eq!(catalog.rating_distribution().await?.get(5), 1);
    assert_eq!(catalog.rating_distribution().await?.descending(), vec![(5, 1)]);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_factories_build_reviews_and_votes(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (catalog, ada) = pair().await?;
    let review = Review::factory()
        .for_reviewable(&r(&catalog))
        .by_author(&r(&ada))
        .approved()
        .verified()
        .helpful_votes(3, 1)
        .create()
        .await?;
    assert!(review.is_approved() && review.verified && review.helpful_score() == 2);
    assert!(review.rating.is_some_and(|rating| (1..=5).contains(&rating)));
    let response = Review::factory().response(&review).by_author(&r(&ada)).create().await?;
    assert_eq!(response.parent_id, Some(review.id));
    let pending = Review::factory()
        .for_reviewable(&r(&catalog))
        .pending()
        .unverified()
        .without_rating()
        .create()
        .await?;
    assert!(pending.is_pending() && pending.rating.is_none());
    let rejected = Review::factory()
        .for_reviewable(&r(&catalog))
        .rejected()
        .rating(2)
        .create()
        .await?;
    assert!(rejected.is_rejected() && rejected.rating == Some(2));
    let voter = common::voter().await?;
    let vote = reviews_for_rust_laravel::ReviewVote::factory()
        .for_review(review.id)
        .by_voter(&r(&voter))
        .unhelpful()
        .create()
        .await?;
    assert!(!vote.helpful && vote.voter() == Some(r(&voter)));
    let helpful = reviews_for_rust_laravel::ReviewVote::factory()
        .for_review(review.id)
        .by_voter(&r(&ada))
        .helpful()
        .create()
        .await?;
    assert!(helpful.helpful);
    assert_eq!(review.votes().await?.len(), 2);
    Ok(())
}

fn create_without_photos() -> Application {
    testing_for_rust_laravel::app::configure(common::DIR, common::provider())
        .with_envs(common::environment(&[("REVIEWS_PHOTOS_ENABLED", "false")]))
        .with_migrations(common::fixture_migrations())
        .refresh_database()
        .create()
}

#[laravel::test(app = create_without_photos)]
async fn with_photos_off_the_media_library_is_optional(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (catalog, ada) = pair().await?;
    let review = about(r(&catalog)).by(r(&ada)).rating(5).create().await?;
    assert!(review.photos().await?.is_empty());
    assert_eq!(review.first_photo_url("").await?, "");
    assert!(matches!(
        about(r(&catalog))
            .by(r(&ada))
            .rating(5)
            .with_photo(common::jpeg(4, 4), "a.jpg")
            .create()
            .await,
        Err(ReviewsError::PhotosDisabled)
    ));
    let summary = about(r(&catalog)).summary().await?;
    assert_eq!((summary.photo_count, summary.reviews_with_photos), (0, 0));
    Ok(())
}
