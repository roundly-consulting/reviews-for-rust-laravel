use laravel::model::update;

use crate::error::ReviewsError;
use crate::events::ReviewVerified;
use crate::models::Review;

/// Sets a review's verified flag (the PHP `MarkReviewVerified`). Dispatches [`ReviewVerified`]
/// when the flag changes; a review already on it is returned as it is.
#[derive(Debug, Clone, Copy, Default)]
pub struct MarkReviewVerified;

impl MarkReviewVerified {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Sets `review`'s flag to `verified`; the review as saved.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn execute(&self, review: &Review, verified: bool) -> Result<Review, ReviewsError> {
        if review.verified == verified {
            return Ok(review.clone());
        }
        let mut saved = review.clone();
        update!(saved { verified }).await?;
        ReviewVerified {
            review: saved.clone(),
            verified,
        }
        .dispatch()
        .await?;
        Ok(saved)
    }
}
