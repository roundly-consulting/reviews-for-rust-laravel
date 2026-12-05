//! The contract's implementation: thin methods that run an action each.

use package_toolkit_for_rust_laravel::reference::ModelRef;
use package_toolkit_for_rust_laravel::{app, async_trait};

use crate::actions::{
    ApproveReview, CreateReview, DeleteReview, ForceDeleteReview, MarkReviewVerified, RecountAllReviews,
    RecountReviews, RejectReview, RemoveReviewVote, RespondToReview, RestoreReview, UpdateReview, VoteOnReview,
};
use crate::contract::ReviewsApi;
use crate::data::{NewReview, ReviewChanges};
use crate::error::ReviewsError;
use crate::models::{Review, ReviewVote};

/// The package's API (the PHP `ReviewsManager`).
#[derive(Debug, Clone, Copy, Default)]
pub struct ReviewsManager;

#[async_trait]
impl ReviewsApi for ReviewsManager {
    async fn create(&self, input: NewReview) -> Result<Review, ReviewsError> {
        running()?;
        CreateReview::new().execute(input).await
    }

    async fn update(&self, review: &Review, changes: ReviewChanges) -> Result<Review, ReviewsError> {
        running()?;
        UpdateReview::new().execute(review, changes).await
    }

    async fn approve(&self, review: &Review) -> Result<Review, ReviewsError> {
        running()?;
        ApproveReview::new().execute(review).await
    }

    async fn reject(&self, review: &Review, reason: Option<String>) -> Result<Review, ReviewsError> {
        running()?;
        RejectReview::new().execute(review, reason).await
    }

    async fn delete(&self, review: &Review) -> Result<Review, ReviewsError> {
        running()?;
        DeleteReview::new().execute(review).await
    }

    async fn restore(&self, review: &Review) -> Result<Review, ReviewsError> {
        running()?;
        RestoreReview::new().execute(review).await
    }

    async fn force_delete(&self, review: &Review) -> Result<(), ReviewsError> {
        running()?;
        ForceDeleteReview::new().execute(review).await
    }

    async fn respond(
        &self,
        review: &Review,
        author: &ModelRef,
        content: String,
        title: Option<String>,
    ) -> Result<Review, ReviewsError> {
        running()?;
        RespondToReview::new().execute(review, author, content, title).await
    }

    async fn vote(&self, review: &Review, voter: &ModelRef, helpful: bool) -> Result<ReviewVote, ReviewsError> {
        running()?;
        VoteOnReview::new().execute(review, voter, helpful).await
    }

    async fn remove_vote(&self, review: &Review, voter: &ModelRef) -> Result<bool, ReviewsError> {
        running()?;
        RemoveReviewVote::new().execute(review, voter).await
    }

    async fn verify(&self, review: &Review) -> Result<Review, ReviewsError> {
        running()?;
        MarkReviewVerified::new().execute(review, true).await
    }

    async fn unverify(&self, review: &Review) -> Result<Review, ReviewsError> {
        running()?;
        MarkReviewVerified::new().execute(review, false).await
    }

    async fn recount(&self, subject: &ModelRef) -> Result<bool, ReviewsError> {
        running()?;
        RecountReviews::new().execute(subject).await
    }

    async fn recount_all(&self, morph: &str) -> Result<Option<u64>, ReviewsError> {
        running()?;
        RecountAllReviews::new().execute(morph).await
    }
}

/// The actions read the database: an error, not a panic, outside a running application.
fn running() -> Result<(), ReviewsError> {
    Ok(app::ensure_running("ReviewsManager")?)
}
