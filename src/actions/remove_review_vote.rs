use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::recount_review_votes::with_recount;
use crate::error::ReviewsError;
use crate::events::ReviewVoteRemoved;
use crate::models::{Review, ReviewVote};
use crate::support::hosts::key;

/// Withdraws a voter's vote on a review (the PHP `RemoveReviewVote`), rebuilding the tallies in
/// the same transaction. Dispatches [`ReviewVoteRemoved`] when there was a vote.
#[derive(Debug, Clone, Copy, Default)]
pub struct RemoveReviewVote;

impl RemoveReviewVote {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Removes `voter`'s vote on `review`: whether there was one.
    ///
    /// # Errors
    ///
    /// `UnsupportedKey` for a non-integer voter key, or a database error.
    pub async fn execute(&self, review: &Review, voter: &ModelRef) -> Result<bool, ReviewsError> {
        let voter_id = key(voter)?;
        let (deleted, review) = with_recount(review, async || {
            Ok(ReviewVote::query()
                .filter(
                    ReviewVote::review_id.eq(review.id)
                        & ReviewVote::voter_type.eq(Some(voter.kind.clone()))
                        & ReviewVote::voter_id.eq(Some(voter_id)),
                )
                .delete()
                .await?)
        })
        .await?;
        if deleted == 0 {
            return Ok(false);
        }
        ReviewVoteRemoved {
            review,
            voter: voter.clone(),
        }
        .dispatch()
        .await?;
        Ok(true)
    }
}
