use laravel::model::update;

use crate::enums::ReviewStatus;
use crate::error::ReviewsError;
use crate::events::ReviewRejected;
use crate::models::Review;

/// Rejects a review (the PHP `RejectReview`), clearing `approved_at` and keeping the reason under
/// `meta.rejection_reason`. Dispatches [`ReviewRejected`]. A rejected review is returned as it
/// is, without a write or an event.
#[derive(Debug, Clone, Copy, Default)]
pub struct RejectReview;

impl RejectReview {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Rejects `review`, optionally saying why; the review as saved.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn execute(&self, review: &Review, reason: Option<String>) -> Result<Review, ReviewsError> {
        if review.is_rejected() {
            return Ok(review.clone());
        }
        let mut meta = review.meta.clone();
        if let Some(reason) = &reason {
            let mut stored = meta.unwrap_or_default();
            stored
                .0
                .insert("rejection_reason".to_owned(), serde_json::Value::String(reason.clone()));
            meta = Some(stored);
        }
        let mut saved = review.clone();
        update!(saved {
            status: ReviewStatus::Rejected,
            approved_at: None,
            meta,
        })
        .await?;
        ReviewRejected {
            review: saved.clone(),
            reason,
        }
        .dispatch()
        .await?;
        Ok(saved)
    }
}
