use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::error::ReviewsError;
use crate::support::hosts::registry;

/// Rebuilds one subject's cached `reviews_count` / `reviews_avg` columns (the PHP
/// `recountReviews()`), for a subject model registered with
/// [`ReviewsServiceProvider::aggregates`](crate::ReviewsServiceProvider::aggregates).
#[derive(Debug, Clone, Copy, Default)]
pub struct RecountReviews;

impl RecountReviews {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Recounts `subject`: whether its model keeps aggregates (nothing is written otherwise).
    ///
    /// # Errors
    ///
    /// `UnsupportedKey` for a non-integer key, or a database error.
    pub async fn execute(&self, subject: &ModelRef) -> Result<bool, ReviewsError> {
        registry().await.recount(subject).await
    }
}
