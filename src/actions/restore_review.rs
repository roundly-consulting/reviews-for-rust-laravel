use laravel::model::update;

use crate::error::ReviewsError;
use crate::events::ReviewRestored;
use crate::models::Review;

/// Restores a deleted review (the PHP model's `restore()`). Dispatches [`ReviewRestored`]; a live
/// review is returned as it is.
#[derive(Debug, Clone, Copy, Default)]
pub struct RestoreReview;

impl RestoreReview {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Restores `review`; the review as saved.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn execute(&self, review: &Review) -> Result<Review, ReviewsError> {
        if !review.trashed() {
            return Ok(review.clone());
        }
        let mut saved = review.clone();
        update!(saved { deleted_at: None }).await?;
        ReviewRestored { review: saved.clone() }.dispatch().await?;
        Ok(saved)
    }
}
