//! Helpful votes: one per voter per review, flipped on a re-vote, tallied in the same
//! transaction.

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use laravel::event;
use laravel::testing::prelude::*;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use reviews_for_rust_laravel::events::{ReviewVoteRemoved, ReviewVoted};
use reviews_for_rust_laravel::{CanVoteOnReviews, Review, ReviewVote, ReviewsError, about, reviews};

use common::r;

async fn review() -> laravel::Result<Review> {
    let (catalog, ada) = (common::catalog().await?, common::member().await?);
    Ok(about(r(&catalog)).by(r(&ada)).rating(4).create().await?)
}

#[laravel::test(app = common::create)]
async fn votes_are_tallied_and_flipped(app: Application) -> laravel::Result<()> {
    app.travel_to("2026-01-02T03:04:05Z".parse::<laravel::time::Timestamp>()?);
    let events = event::fake();
    let review = review().await?;
    let (grace, linus) = (common::voter().await?, common::voter().await?);
    let first = grace.vote_on(&review, true).await?;
    linus.vote_on(&review, false).await?;
    app.travel_to("2026-01-02T04:00:00Z".parse::<laravel::time::Timestamp>()?);
    let flipped = linus.vote_on(&review, true).await?;
    assert!(flipped.helpful);
    assert_eq!(ReviewVote::query().count().await?, 2, "a re-vote flips the voter's row");
    let stored = Review::query().find(review.id).await?.expect("stored");
    assert_eq!(
        (stored.helpful_count, stored.unhelpful_count, stored.helpful_score()),
        (2, 0, 2)
    );
    assert_eq!(
        stored.updated_at, review.updated_at,
        "the tallies don't touch updated_at"
    );
    events.assert_dispatched_times::<ReviewVoted>(3);
    events.assert_dispatched_where::<ReviewVoted>(|event| event.review.helpful_count == 2 && event.vote.id != first.id);
    assert!(grace.has_voted_on(&review).await? && grace.voted_helpful_on(&review).await?);
    // The same vote again is no change, still announced.
    grace.vote_on(&review, true).await?;
    events.assert_dispatched_times::<ReviewVoted>(4);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_vote_can_be_withdrawn(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let events = event::fake();
    let review = review().await?;
    let grace = common::voter().await?;
    grace.vote_on(&review, false).await?;
    assert!(grace.has_voted_on(&review).await? && !grace.voted_helpful_on(&review).await?);
    assert!(grace.remove_vote_from(&review).await?);
    assert!(!grace.remove_vote_from(&review).await?, "nothing left to remove");
    events.assert_dispatched_times::<ReviewVoteRemoved>(1);
    events.assert_dispatched_where::<ReviewVoteRemoved>(|event| {
        event.voter == r(&grace) && event.review.unhelpful_count == 0
    });
    let stored = Review::query().find(review.id).await?.expect("stored");
    assert_eq!((stored.helpful_count, stored.unhelpful_count), (0, 0));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn votes_follow_the_voter_type(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let review = review().await?;
    let api = reviews().await?;
    // A member and a voter may share a key: they are different voters.
    let member = common::member().await?;
    let as_voter = ModelRef::new("Voter", member.id);
    api.vote(&review, &r(&member), true).await?;
    api.vote(&review, &as_voter, false).await?;
    assert_eq!(review.votes().await?.len(), 2);
    let uuid = ModelRef::new("Voter", "0190a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b");
    assert!(matches!(
        api.vote(&review, &uuid, true).await,
        Err(ReviewsError::UnsupportedKey(_))
    ));
    assert!(matches!(
        api.remove_vote(&review, &uuid).await,
        Err(ReviewsError::UnsupportedKey(_))
    ));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn concurrent_votes_by_one_voter_keep_one_row(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let review = review().await?;
    let grace = common::voter().await?;
    let api = reviews().await?;
    let voter = r(&grace);
    let (a, b) = tokio::join!(api.vote(&review, &voter, true), api.vote(&review, &voter, false));
    a?;
    b?;
    assert_eq!(ReviewVote::query().count().await?, 1);
    let stored = Review::query().find(review.id).await?.expect("stored");
    assert_eq!(stored.helpful_count + stored.unhelpful_count, 1);
    Ok(())
}
