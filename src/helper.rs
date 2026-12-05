//! The facade stand-ins: the API as registered in the container, and the subject-scoped reads and
//! builder (the PHP `Reviews::for($model)->by($author)`).

use std::path::PathBuf;

use laravel::container::Inject;
use laravel::db::Builder;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::contract::ReviewsApi;
use crate::data::{Distribution, Meta, NewReview, PendingPhoto, RatingSummary};
use crate::error::ReviewsError;
use crate::models::Review;
use crate::support::reads;

/// The package's API, as registered in the container: the manager, or a fake in tests.
///
/// # Errors
///
/// [`NoApplication`](package_toolkit_for_rust_laravel::app::NoApplication) outside a running
/// application (never a panic), or the container's error when the provider isn't registered.
pub async fn reviews() -> laravel::Result<Inject<dyn ReviewsApi>> {
    package_toolkit_for_rust_laravel::app::resolve::<dyn ReviewsApi>().await
}

/// [`reviews()`], with the package's error.
pub(crate) async fn api() -> Result<Inject<dyn ReviewsApi>, ReviewsError> {
    Ok(reviews().await?)
}

/// The reviews of `reviewable` (the PHP `Reviews::for($model)`): its rating reads, and
/// [`by`](ReviewableScope::by) to write one.
pub fn about(reviewable: ModelRef) -> ReviewableScope {
    ReviewableScope { reviewable }
}

/// One subject's reviews. The reads count approved, live, top-level reviews only: pending and
/// rejected reviews, owner responses and deleted reviews never move a rating.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewableScope {
    reviewable: ModelRef,
}

impl ReviewableScope {
    /// The subject.
    #[must_use]
    pub fn reviewable(&self) -> &ModelRef {
        &self.reviewable
    }

    /// Starts a review of the subject by `author`.
    pub fn by(&self, author: ModelRef) -> PendingReview {
        PendingReview {
            input: NewReview::new(self.reviewable.clone(), author),
        }
    }

    /// The subject's reviews (every status, no owner responses, no deleted ones), to narrow and
    /// order further.
    ///
    /// # Errors
    ///
    /// `UnsupportedKey` for a non-integer key.
    pub fn query(&self) -> Result<Builder<Review>, ReviewsError> {
        reads::reviews_of(&self.reviewable)
    }

    /// The average rating; `None` without a rated, approved review.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn average(&self) -> Result<Option<f64>, ReviewsError> {
        reads::average(&self.reviewable).await
    }

    /// How many approved reviews (text-only ones included).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn count(&self) -> Result<u64, ReviewsError> {
        reads::count(&self.reviewable).await
    }

    /// Approved reviews per rating, highest first.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn distribution(&self) -> Result<Distribution, ReviewsError> {
        reads::distribution(&self.reviewable).await
    }

    /// Photos across the approved reviews (0 with photos off).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn photo_count(&self) -> Result<u64, ReviewsError> {
        reads::photo_count(&self.reviewable).await
    }

    /// Approved reviews with at least one photo (0 with photos off).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn reviews_with_photos(&self) -> Result<u64, ReviewsError> {
        reads::reviews_with_photos(&self.reviewable).await
    }

    /// Everything above in one struct.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn summary(&self) -> Result<RatingSummary, ReviewsError> {
        reads::summary(&self.reviewable).await
    }
}

/// A review being built (the PHP `PendingReview`). [`create`](Self::create) goes through
/// [`reviews()`], so a fake sees it.
#[derive(Debug, Clone, PartialEq)]
#[must_use]
pub struct PendingReview {
    input: NewReview,
}

impl PendingReview {
    /// Rated `rating` (`None`: text only).
    pub fn rating(mut self, rating: impl Into<Option<i64>>) -> Self {
        self.input.rating = rating.into();
        self
    }

    /// Titled `title`.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.input.title = Some(title.into());
        self
    }

    /// With `content` (stored exactly as given).
    pub fn content(mut self, content: impl Into<String>) -> Self {
        self.input.content = Some(content.into());
        self
    }

    /// With free-form `meta`.
    pub fn meta(mut self, meta: Meta) -> Self {
        self.input.meta = Some(meta);
        self
    }

    /// Approved whatever the moderator says.
    pub fn approved(mut self) -> Self {
        self.input.approved = true;
        self
    }

    /// Verified (a confirmed purchase or reviewer).
    pub fn verified(mut self) -> Self {
        self.input.verified = true;
        self
    }

    /// With an uploaded photo.
    pub fn with_photo(mut self, bytes: impl Into<Vec<u8>>, name: impl Into<String>) -> Self {
        self.input.photos.push(PendingPhoto::Bytes {
            bytes: bytes.into(),
            name: name.into(),
        });
        self
    }

    /// With a photo from a local file.
    pub fn with_photo_from_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.input.photos.push(PendingPhoto::Path(path.into()));
        self
    }

    /// With a photo fetched from `url` (through the media library's SSRF guard).
    pub fn with_photo_from_url(mut self, url: impl Into<String>) -> Self {
        self.input.photos.push(PendingPhoto::Url(url.into()));
        self
    }

    /// With a photo copied from `path` on `disk` (`None`: the media library's default disk).
    pub fn with_photo_from_disk(mut self, path: impl Into<String>, disk: Option<&str>) -> Self {
        self.input.photos.push(PendingPhoto::Disk {
            path: path.into(),
            disk: disk.map(str::to_owned),
        });
        self
    }

    /// With a draft photo uploaded earlier, by its token.
    pub fn with_draft_photo(mut self, token: impl Into<String>) -> Self {
        self.input.photos.push(PendingPhoto::Draft(token.into()));
        self
    }

    /// The input as built.
    pub fn input(&self) -> &NewReview {
        &self.input
    }

    /// Writes the review.
    ///
    /// # Errors
    ///
    /// As [`ReviewsApi::create`].
    pub async fn create(self) -> Result<Review, ReviewsError> {
        api().await?.create(self.input).await
    }
}
