use laravel::db;
use laravel::model::{create, update};
use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::recount_review_votes::with_recount;
use super::transaction;
use crate::error::ReviewsError;
use crate::events::ReviewVoted;
use crate::models::{Review, ReviewVote};
use crate::support::hosts::key;

/// Casts a voter's helpful (or unhelpful) vote on a review (the PHP `VoteOnReview`): one vote per
/// voter per review, so voting again flips the existing vote. The tallies are rebuilt in the same
/// transaction. Dispatches [`ReviewVoted`] with the review's new tallies.
///
/// The insert runs in a savepoint: should a concurrent vote by the same voter win the unique
/// index, the loser flips that row instead of failing.
#[derive(Debug, Clone, Copy, Default)]
pub struct VoteOnReview;

impl VoteOnReview {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// `voter` votes on `review`; the vote.
    ///
    /// # Errors
    ///
    /// `UnsupportedKey` for a non-integer voter key, or a database error.
    pub async fn execute(&self, review: &Review, voter: &ModelRef, helpful: bool) -> Result<ReviewVote, ReviewsError> {
        let voter_id = key(voter)?;
        let (vote, review) = with_recount(review, async || {
            if let Some(vote) = existing(review.id, voter, voter_id).await? {
                return flip(vote, helpful).await;
            }
            let inserted = transaction(async || {
                Ok(create!(ReviewVote {
                    review_id: review.id,
                    voter_type: Some(voter.kind.clone()),
                    voter_id: Some(voter_id),
                    helpful: helpful,
                })
                .await?)
            })
            .await;
            match inserted {
                Ok(vote) => Ok(vote),
                Err(ReviewsError::Framework(error)) if db::is_unique_violation(&error) => {
                    match existing(review.id, voter, voter_id).await? {
                        Some(vote) => flip(vote, helpful).await,
                        None => Err(ReviewsError::Framework(error)),
                    }
                }
                Err(error) => Err(error),
            }
        })
        .await?;
        ReviewVoted {
            review,
            vote: vote.clone(),
        }
        .dispatch()
        .await?;
        Ok(vote)
    }
}

async fn existing(
    review: i64,
    voter: &ModelRef,
    voter_id: crate::keys::HostKey,
) -> Result<Option<ReviewVote>, ReviewsError> {
    Ok(ReviewVote::query()
        .filter(
            ReviewVote::review_id.eq(review)
                & ReviewVote::voter_type.eq(Some(voter.kind.clone()))
                & ReviewVote::voter_id.eq(Some(voter_id)),
        )
        .first()
        .await?)
}

async fn flip(mut vote: ReviewVote, helpful: bool) -> Result<ReviewVote, ReviewsError> {
    update!(vote { helpful: helpful }).await?;
    Ok(vote)
}
