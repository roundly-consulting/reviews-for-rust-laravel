use laravel::model::create;
use media_library_for_rust_laravel::data::AddMedia;
use media_library_for_rust_laravel::{MediaConfig, ModelMedia};

use super::moderate_review::settle;
use super::{transaction, validate};
use crate::config::ReviewsConfig;
use crate::data::{NewReview, PendingPhoto, ReviewSubmission};
use crate::error::{ReviewsError, framework};
use crate::events::{ReviewApproved, ReviewCreated, ReviewRejected};
use crate::models::Review;
use crate::support::hosts::{key, registry};

/// Writes a review (the PHP `CreateReview`): checks the rating and the "a rating or content"
/// rule, refuses a second review by the same author when `REVIEWS_ONE_PER_AUTHOR` is on, lets the
/// moderator settle the status, and stores the review with its photos atomically.
///
/// With one review per author, the write takes the author's row lock and re-checks for a
/// duplicate with a locking read, in the same transaction: one author's concurrent submissions
/// (a double click, a retry) serialise, and the second sees the first. The author's model must be
/// registered with [`ReviewsServiceProvider::author`](crate::ReviewsServiceProvider::author) for
/// that lock; an unregistered one is refused rather than left racing.
///
/// Dispatches [`ReviewCreated`], then [`ReviewApproved`] or [`ReviewRejected`] when the review
/// lands approved or rejected, once the review and its photos are stored.
#[derive(Debug, Clone, Copy, Default)]
pub struct CreateReview;

impl CreateReview {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Writes `input`.
    ///
    /// # Errors
    ///
    /// `Empty`, `InvalidRating`, `Duplicate`, `PhotosDisabled`, `TooManyPhotos`,
    /// `UnregisteredAuthor`, `UnsupportedKey`, a photo the media library refuses, or a database
    /// error.
    pub async fn execute(&self, input: NewReview) -> Result<Review, ReviewsError> {
        let config = ReviewsConfig::current();
        validate::content(input.rating, input.content.as_deref())?;
        validate::rating(input.rating, &config)?;
        let author_id = key(&input.author)?;
        let reviewable_id = key(&input.reviewable)?;
        // Fast path: an obvious duplicate is refused before the moderator spends anything on it.
        // The authoritative check runs again under the author's lock below.
        if config.one_per_author {
            guard_against_duplicate(&input, false).await?;
        }
        // Refused before the moderator runs; the PHP twin finds the same inside its transaction.
        if !input.photos.is_empty() {
            if !config.photos_enabled {
                return Err(ReviewsError::PhotosDisabled);
            }
            let max = config.photo_limit()?;
            if max > 0 && input.photos.len() as u64 > max {
                return Err(ReviewsError::TooManyPhotos { max });
            }
        }
        let submission = ReviewSubmission {
            review: None,
            author: Some(input.author.clone()),
            reviewable: Some(input.reviewable.clone()),
            rating: input.rating,
            title: input.title.clone(),
            content: input.content.clone(),
            meta: input.meta.clone(),
            verified: input.verified,
        };
        let settled = settle(&submission, None, input.approved || config.auto_approve, None, &config).await?;
        let write = async || {
            if config.one_per_author {
                registry().await.lock_author(&input.author).await?;
                guard_against_duplicate(&input, true).await?;
            }
            let review = create!(Review {
                reviewable_type: Some(input.reviewable.kind.clone()),
                reviewable_id: Some(reviewable_id),
                author_type: Some(input.author.kind.clone()),
                author_id: Some(author_id),
                rating: input.rating,
                status: settled.status,
                verified: input.verified,
                title: input.title.clone(),
                content: input.content.clone(),
                meta: settled.meta.clone(),
                approved_at: settled.approved_at,
            })
            .await?;
            attach_photos(&review, &input.photos, &config).await?;
            Ok(review)
        };
        // The author's row lock lasts as long as a transaction on its model's connection, so an
        // author on another connection gets one around the whole write (as the PHP twin does).
        let elsewhere = if config.one_per_author {
            registry().await.author_connection(&input.author)
        } else {
            None
        };
        let review = match elsewhere {
            Some(connection) => laravel::db::connection(connection)?
                .transaction(async |_tx| transaction(write).await.map_err(framework))
                .await
                .map_err(ReviewsError::lift)?,
            None => transaction(write).await?,
        };
        ReviewCreated { review: review.clone() }.dispatch().await?;
        if review.is_approved() {
            ReviewApproved { review: review.clone() }.dispatch().await?;
        } else if review.is_rejected() {
            ReviewRejected {
                review: review.clone(),
                reason: settled.outcome.reason,
            }
            .dispatch()
            .await?;
        }
        Ok(review)
    }
}

/// Refuses a second review (owner responses don't count) by the author of the subject. Under the
/// author's lock the read is a locking one: inside a REPEATABLE READ transaction a plain read
/// would answer from a snapshot taken before the lock was granted.
async fn guard_against_duplicate(input: &NewReview, locking: bool) -> Result<(), ReviewsError> {
    let query = Review::query().filter(
        Review::top_level() & Review::kept() & Review::authored_by(&input.author) & Review::about(&input.reviewable),
    );
    let exists = if locking {
        query.lock_for_update().value(Review::id).await?.is_some()
    } else {
        query.exists().await?
    };
    if exists {
        return Err(ReviewsError::Duplicate);
    }
    Ok(())
}

async fn attach_photos(review: &Review, photos: &[PendingPhoto], config: &ReviewsConfig) -> Result<(), ReviewsError> {
    if photos.is_empty() {
        return Ok(());
    }
    let bucket = config.photo_bucket();
    let media = ModelMedia::new(review.model_ref());
    for photo in photos {
        let add = match photo {
            PendingPhoto::Bytes { bytes, name } => AddMedia::from_bytes(bytes.clone(), name.clone()),
            PendingPhoto::Path(path) => AddMedia::from_path(path.clone()),
            PendingPhoto::Url(url) => AddMedia::from_url(url.clone()),
            PendingPhoto::Disk { path, disk } => {
                let disk = match disk {
                    Some(disk) => disk.clone(),
                    None => laravel::context::Context::current()
                        .and_then(|_| laravel::config().get::<MediaConfig>().map(|media| media.disk.clone()))
                        .unwrap_or_else(|| "public".to_owned()),
                };
                AddMedia::from_disk(disk, path.clone())
            }
            PendingPhoto::Draft(token) => {
                media.bind_draft(token, &bucket).await?;
                continue;
            }
        };
        media.add(add.to_bucket(bucket.clone())).await?;
    }
    Ok(())
}
