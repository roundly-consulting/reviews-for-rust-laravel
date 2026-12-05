//! A vote write and its tally recount in one transaction (the PHP `RecountReviewVotes`).

use laravel::db::{self, Values, col};

use super::transaction;
use crate::error::ReviewsError;
use crate::models::{Review, ReviewVote};

/// Runs `change` under `review`'s row lock (`FOR UPDATE`), then rebuilds its helpful/unhelpful
/// tallies from the votes, in the same transaction; `change`'s result and the review with its new
/// tallies.
///
/// The review lock serialises every vote write on one review, so two concurrent recounts can't
/// each miss the other's vote. The tallies are read through a shared-locked derived table and
/// written without touching `updated_at`, as the PHP twin's query-builder update does.
pub(crate) async fn with_recount<T>(
    review: &Review,
    change: impl AsyncFnOnce() -> Result<T, ReviewsError>,
) -> Result<(T, Review), ReviewsError> {
    let id = review.id;
    transaction(async || {
        Review::query()
            .filter(Review::id.eq(id))
            .lock_for_update()
            .value(Review::id)
            .await?;
        let result = change().await?;
        let votes = |helpful: bool| {
            db::table(db::sub(
                ReviewVote::query()
                    .filter(ReviewVote::review_id.eq(id) & ReviewVote::helpful.eq(helpful))
                    .select_column("id")
                    .shared_lock(),
                "locked_votes",
            ))
            .count()
        };
        let helpful = i64::try_from(votes(true).await?).unwrap_or(i64::MAX);
        let unhelpful = i64::try_from(votes(false).await?).unwrap_or(i64::MAX);
        db::table("reviews")
            .filter(col("id").eq(id))
            .update(
                Values::new()
                    .set("helpful_count", helpful)
                    .set("unhelpful_count", unhelpful),
            )
            .await?;
        let mut review = review.clone();
        review.helpful_count = helpful;
        review.unhelpful_count = unhelpful;
        Ok((result, review))
    })
    .await
}
