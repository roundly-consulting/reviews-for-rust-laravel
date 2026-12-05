use laravel::model::Model;
use media_library_for_rust_laravel::{Media, ModelMedia};

use super::transaction;
use crate::config::ReviewsConfig;
use crate::error::ReviewsError;
use crate::events::ReviewForceDeleted;
use crate::models::Review;

/// Deletes a review for good (the PHP model's `forceDelete()` with the package's hooks): its
/// owner responses go first (deleted ones too), each with its photos, then the review's own
/// photos (whatever the photos switch says: this is the erasure path), then the row, whose votes
/// cascade. Dispatches [`ReviewForceDeleted`].
#[derive(Debug, Clone, Copy, Default)]
pub struct ForceDeleteReview;

impl ForceDeleteReview {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Deletes `review` and what hangs on it.
    ///
    /// # Errors
    ///
    /// A database or media error; nothing is deleted from the database then.
    pub async fn execute(&self, review: &Review) -> Result<(), ReviewsError> {
        transaction(async || {
            let responses = Review::query().filter(Review::answering(review.id)).get().await?;
            for response in responses {
                purge_photos(&response).await?;
                response.delete().await?;
            }
            purge_photos(review).await?;
            review.clone().delete().await?;
            Ok(())
        })
        .await?;
        ReviewForceDeleted { review: review.clone() }.dispatch().await?;
        Ok(())
    }
}

/// Clears the review's photos bucket when it holds anything (so a host that never registered
/// reviews with the media library isn't asked to).
async fn purge_photos(review: &Review) -> Result<(), ReviewsError> {
    let bucket = ReviewsConfig::current().photo_bucket();
    let stored = Media::query()
        .filter(
            Media::model_type.eq(Some(Review::META.morph.to_owned()))
                & Media::model_id.eq(Some(review.id.to_string()))
                & Media::bucket_name.eq(bucket.clone()),
        )
        .exists()
        .await?;
    if stored {
        ModelMedia::new(review.model_ref()).clear(&bucket).await?;
    }
    Ok(())
}
