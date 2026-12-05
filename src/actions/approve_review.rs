use laravel::model::update;

use super::now;
use crate::error::ReviewsError;
use crate::events::ReviewApproved;
use crate::models::Review;

/// Approves a review (the PHP `ApproveReview`), stamping `approved_at` and dropping a rejection
/// reason that no longer stands. Dispatches [`ReviewApproved`]. An approved review is returned
/// as it is, without a write or an event.
#[derive(Debug, Clone, Copy, Default)]
pub struct ApproveReview;

impl ApproveReview {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Approves `review`; the review as saved.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn execute(&self, review: &Review) -> Result<Review, ReviewsError> {
        if review.is_approved() {
            return Ok(review.clone());
        }
        let mut meta = review.meta.clone();
        if let Some(stored) = meta.as_mut() {
            // Emptied, it is stored as `[]`, as the PHP twin's collection cast writes it.
            stored.0.remove("rejection_reason");
        }
        let mut saved = review.clone();
        update!(saved {
            status: crate::enums::ReviewStatus::Approved,
            approved_at: Some(now()),
            meta,
        })
        .await?;
        ReviewApproved { review: saved.clone() }.dispatch().await?;
        Ok(saved)
    }
}
