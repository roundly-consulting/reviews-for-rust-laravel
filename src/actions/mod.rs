//! The use cases, one struct each. The manager runs them; hosts may too.

mod approve_review;
mod create_review;
mod delete_review;
mod force_delete_review;
mod mark_review_verified;
pub(crate) mod moderate_review;
mod recount_all_reviews;
pub(crate) mod recount_review_votes;
mod recount_reviews;
mod reject_review;
mod remove_review_vote;
mod respond_to_review;
mod restore_review;
mod update_review;
pub(crate) mod validate;
mod vote_on_review;

use laravel::db;
use laravel::time::Timestamp;

pub use approve_review::ApproveReview;
pub use create_review::CreateReview;
pub use delete_review::DeleteReview;
pub use force_delete_review::ForceDeleteReview;
pub use mark_review_verified::MarkReviewVerified;
pub use recount_all_reviews::RecountAllReviews;
pub use recount_reviews::RecountReviews;
pub use reject_review::RejectReview;
pub use remove_review_vote::RemoveReviewVote;
pub use respond_to_review::RespondToReview;
pub use restore_review::RestoreReview;
pub use update_review::UpdateReview;
pub use vote_on_review::VoteOnReview;

use crate::error::{ReviewsError, framework};

/// Runs `work` in a transaction (a savepoint inside the caller's).
pub(crate) async fn transaction<T>(work: impl AsyncFnOnce() -> Result<T, ReviewsError>) -> Result<T, ReviewsError> {
    db::transaction(async move |_tx| work().await.map_err(framework))
        .await
        .map_err(ReviewsError::lift)
}

/// Now, truncated to the whole second (the PHP twin's `timestamp` columns).
pub(crate) fn now() -> Timestamp {
    let now = laravel::now().timestamp();
    Timestamp::from_second(now.as_second()).unwrap_or(now)
}
