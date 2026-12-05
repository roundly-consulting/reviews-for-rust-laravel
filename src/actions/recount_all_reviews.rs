use crate::error::ReviewsError;
use crate::support::hosts::registry;

/// Rebuilds the cached aggregate columns of every row of one subject model (the PHP
/// `reviews:recount` command), a hundred keys at a time.
#[derive(Debug, Clone, Copy, Default)]
pub struct RecountAllReviews;

impl RecountAllReviews {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Recounts every row of the model registered under `morph`: how many, or `None` when no
    /// model keeping aggregates is registered under it.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn execute(&self, morph: &str) -> Result<Option<u64>, ReviewsError> {
        registry().await.recount_all(morph).await
    }
}
