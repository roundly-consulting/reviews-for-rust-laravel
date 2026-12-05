use laravel::model::update;

use super::now;
use crate::error::ReviewsError;
use crate::events::ReviewDeleted;
use crate::models::Review;

/// Deletes a review softly (the PHP `DeleteReview` on a `SoftDeletes` model): stamps
/// `deleted_at`, keeps the row, its votes and its photos. Dispatches [`ReviewDeleted`].
#[derive(Debug, Clone, Copy, Default)]
pub struct DeleteReview;

impl DeleteReview {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Trashes `review`; the review as saved.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn execute(&self, review: &Review) -> Result<Review, ReviewsError> {
        let mut saved = review.clone();
        update!(saved {
            deleted_at: Some(now())
        })
        .await?;
        ReviewDeleted { review: saved.clone() }.dispatch().await?;
        Ok(saved)
    }
}
