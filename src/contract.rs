//! The package's API: what the [`reviews()`](crate::reviews) helper resolves.

use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::data::{NewReview, ReviewChanges};
use crate::error::ReviewsError;
use crate::models::{Review, ReviewVote};

/// Everything the package writes: reviews, their moderation, owner responses, helpful votes, the
/// verified flag, deletion and the cached aggregates. Host models come in as `{type, id}`
/// references ([`ModelRef`]). Reads (a subject's summary, average, distribution) live on
/// [`about()`](crate::about), which every implementation shares.
#[async_trait]
pub trait ReviewsApi: Send + Sync {
    /// Writes a review.
    async fn create(&self, input: NewReview) -> Result<Review, ReviewsError>;

    /// Edits a review, re-moderating an edit to its rating, title or content.
    async fn update(&self, review: &Review, changes: ReviewChanges) -> Result<Review, ReviewsError>;

    /// Approves a review.
    async fn approve(&self, review: &Review) -> Result<Review, ReviewsError>;

    /// Rejects a review, optionally saying why.
    async fn reject(&self, review: &Review, reason: Option<String>) -> Result<Review, ReviewsError>;

    /// Deletes a review softly.
    async fn delete(&self, review: &Review) -> Result<Review, ReviewsError>;

    /// Restores a deleted review.
    async fn restore(&self, review: &Review) -> Result<Review, ReviewsError>;

    /// Deletes a review for good, with its owner responses, votes and photos.
    async fn force_delete(&self, review: &Review) -> Result<(), ReviewsError>;

    /// Writes an owner response to a review.
    async fn respond(
        &self,
        review: &Review,
        author: &ModelRef,
        content: String,
        title: Option<String>,
    ) -> Result<Review, ReviewsError>;

    /// `voter` votes a review helpful (or not); voting again flips the vote.
    async fn vote(&self, review: &Review, voter: &ModelRef, helpful: bool) -> Result<ReviewVote, ReviewsError>;

    /// Withdraws `voter`'s vote: whether there was one.
    async fn remove_vote(&self, review: &Review, voter: &ModelRef) -> Result<bool, ReviewsError>;

    /// Marks a review verified.
    async fn verify(&self, review: &Review) -> Result<Review, ReviewsError>;

    /// Marks a review unverified.
    async fn unverify(&self, review: &Review) -> Result<Review, ReviewsError>;

    /// Rebuilds one subject's cached aggregate columns: whether its model keeps them.
    async fn recount(&self, subject: &ModelRef) -> Result<bool, ReviewsError>;

    /// Rebuilds the cached aggregate columns of every row of the subject model registered under
    /// `morph`: how many, or `None` when none is.
    async fn recount_all(&self, morph: &str) -> Result<Option<u64>, ReviewsError>;
}
