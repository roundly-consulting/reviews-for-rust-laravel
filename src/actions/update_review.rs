use laravel::model::update;

use super::moderate_review::settle;
use super::validate;
use crate::config::ReviewsConfig;
use crate::data::{ReviewChanges, ReviewSubmission};
use crate::error::ReviewsError;
use crate::events::{ReviewApproved, ReviewRejected, ReviewUpdated, ReviewVerified};
use crate::models::Review;

/// Edits a review (the PHP `UpdateReview`). An edit to the rating, title or content of a review
/// that is neither rejected nor an owner response goes through moderation again: auto-approve
/// approves it, otherwise the moderator decides and an undecided edit returns to the default
/// status (`REVIEWS_RESET_STATUS_ON_EDIT`, on by default) or keeps its status.
///
/// Dispatches [`ReviewUpdated`]; [`ReviewVerified`] when the verified flag really changed; and
/// [`ReviewApproved`] or [`ReviewRejected`] when re-moderation moved the status there.
#[derive(Debug, Clone, Copy, Default)]
pub struct UpdateReview;

impl UpdateReview {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Applies `changes` to `review`; the review as saved.
    ///
    /// # Errors
    ///
    /// `InvalidRating`, `Empty` (new content that leaves a text-only review blank), or a database
    /// error.
    pub async fn execute(&self, review: &Review, changes: ReviewChanges) -> Result<Review, ReviewsError> {
        let config = ReviewsConfig::current();
        let before = review.status;
        let title = changes.title.or_else(|| review.title.clone());
        let content = changes.content.or_else(|| review.content.clone());
        if changes.rating.is_some() {
            validate::rating(changes.rating, &config)?;
        }
        let rating = changes.rating.or(review.rating);
        let meta = changes.meta.or_else(|| review.meta.clone());
        let verified = changes.verified.unwrap_or(review.verified);
        // An edit can't clear a rating, so only new content can empty a review.
        validate::content(rating, content.as_deref())?;

        let text_changed = rating != review.rating || title != review.title || content != review.content;
        let mut status = review.status;
        let mut approved_at = review.approved_at;
        let mut stored_meta = meta;
        let mut outcome = None;
        if text_changed && !review.is_response() && !review.is_rejected() {
            let submission = ReviewSubmission {
                review: Some(review.id),
                author: review.author(),
                reviewable: review.reviewable(),
                rating,
                title: title.clone(),
                content: content.clone(),
                meta: stored_meta.clone(),
                verified,
            };
            let undecided = if config.reset_status_on_edit {
                None
            } else {
                Some(review.status)
            };
            let settled = settle(&submission, review.approved_at, config.auto_approve, undecided, &config).await?;
            status = settled.status;
            approved_at = settled.approved_at;
            stored_meta = settled.meta;
            outcome = Some(settled.outcome);
        }
        let verified_changed = verified != review.verified;

        let mut saved = review.clone();
        update!(saved {
            title,
            content,
            rating,
            meta: stored_meta,
            verified,
            status,
            approved_at,
        })
        .await?;

        ReviewUpdated { review: saved.clone() }.dispatch().await?;
        if verified_changed {
            ReviewVerified {
                review: saved.clone(),
                verified: saved.verified,
            }
            .dispatch()
            .await?;
        }
        if let Some(outcome) = outcome
            && saved.status != before
        {
            if saved.is_approved() {
                ReviewApproved { review: saved.clone() }.dispatch().await?;
            } else if saved.is_rejected() {
                ReviewRejected {
                    review: saved.clone(),
                    reason: outcome.reason,
                }
                .dispatch()
                .await?;
            }
        }
        Ok(saved)
    }
}
