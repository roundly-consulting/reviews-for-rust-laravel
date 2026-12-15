//! The package's one error type, with the PHP twin's (translated) exception messages.

use media_library_for_rust_laravel::MediaError;
use package_toolkit_for_rust_laravel::config::ConfigError;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use package_toolkit_for_rust_laravel::translation;

/// Everything the reviews API can fail with. User-facing messages are the PHP twin's, in the
/// current locale.
#[derive(Debug, Clone, thiserror::Error, laravel::errors::Status)]
#[non_exhaustive]
pub enum ReviewsError {
    /// `InvalidRatingException::outOfRange()`: the rating is outside the configured range.
    #[error("{}", out_of_range(*given, *min, *max))]
    #[status(422)]
    InvalidRating {
        /// The rating given.
        given: i64,
        /// The lowest rating.
        min: i64,
        /// The highest rating.
        max: i64,
    },

    /// `InvalidReviewException::empty()`: no rating and no content beyond whitespace.
    #[error("{}", translation::trans("reviews::messages.review.empty"))]
    #[status(422)]
    Empty,

    /// `InvalidReviewException::duplicate()`: the author already reviewed the subject
    /// (`REVIEWS_ONE_PER_AUTHOR`).
    #[error("{}", translation::trans("reviews::messages.review.duplicate"))]
    #[status(409)]
    Duplicate,

    /// `InvalidReviewException::tooManyPhotos()`: the review would exceed the photo limit.
    #[error("{}", too_many(*max))]
    #[status(422)]
    TooManyPhotos {
        /// The limit.
        max: u64,
    },

    /// `InvalidReviewException::photosDisabled()`: photos were attached with photos off.
    #[error("{}", translation::trans("reviews::messages.photos.disabled"))]
    #[status(422)]
    PhotosDisabled,

    /// With `REVIEWS_ONE_PER_AUTHOR` on, the author's model isn't registered with the provider
    /// (`.author::<User>()`), so its row can't be locked: the one-review rule would not hold
    /// under concurrency. A host wiring error.
    #[error("The author model [{morph}] isn't registered with ReviewsServiceProvider::author().")]
    #[status(500)]
    UnregisteredAuthor {
        /// The author's morph name.
        morph: String,
    },

    /// A host model reference whose key isn't one the reviews columns hold: an integer
    /// (`REVIEWS_KEY_TYPE=bigint`; `7` or `"7"`, never `"07"` or `"+7"`), or a UUID / ULID with the
    /// `uuid-keys` / `ulid-keys` feature, each in its canonical spelling.
    #[error("Only {} model keys are supported, [{}#{}] given.", crate::keys::described(), .0.kind, .0.id)]
    #[status(422)]
    UnsupportedKey(ModelRef),

    /// The media library refused a photo (its type, size, URL, …). The media library's own
    /// [`MediaError`] is inside: [`ReviewsError::media`] reads it. The HTTP status is the media
    /// library's own (404 for an unknown draft token, 500 for a storage fault, ...).
    #[error("{0}")]
    // The derive evaluates a non-literal status as an expression over the error, bound as
    // `__laravel_error`; the wrapped error's status depends on which media error it is.
    #[status(media_status(__laravel_error))]
    Media(laravel::Error),

    /// A setting the package can't run with (the PHP `InvalidConfigurationException`).
    #[error("{0}")]
    #[status(500)]
    InvalidConfiguration(ConfigError),

    /// A framework error: the database or the container failed.
    #[error("{0}")]
    #[status(500)]
    Framework(laravel::Error),
}

fn out_of_range(given: i64, min: i64, max: i64) -> String {
    translation::trans_with(
        "reviews::messages.rating.out_of_range",
        &[
            ("given", &given.to_string()),
            ("min", &min.to_string()),
            ("max", &max.to_string()),
        ],
    )
}

fn too_many(max: u64) -> String {
    translation::choice(
        "reviews::messages.photos.too_many",
        i64::try_from(max).unwrap_or(i64::MAX),
        &[("max", &max.to_string())],
    )
}

/// The status of the media library's error inside [`ReviewsError::Media`].
fn media_status(error: &ReviewsError) -> laravel::http::StatusCode {
    match error {
        ReviewsError::Media(inner) => inner.status(),
        _ => laravel::http::StatusCode::UNPROCESSABLE_ENTITY,
    }
}

impl From<laravel::Error> for ReviewsError {
    fn from(error: laravel::Error) -> Self {
        Self::lift(error)
    }
}

impl From<ConfigError> for ReviewsError {
    fn from(error: ConfigError) -> Self {
        Self::InvalidConfiguration(error)
    }
}

impl From<MediaError> for ReviewsError {
    fn from(error: MediaError) -> Self {
        match error {
            MediaError::Framework(inner) => Self::lift(inner),
            other => Self::Media(laravel::Error::from(other)),
        }
    }
}

impl ReviewsError {
    /// The package error inside a framework error (one that crossed a transaction or a
    /// listener), else the framework error itself.
    #[must_use]
    pub fn lift(error: laravel::Error) -> Self {
        if let Some(reviews) = error.downcast_ref::<Self>() {
            return reviews.clone();
        }
        if error.downcast_ref::<MediaError>().is_some() {
            return Self::Media(error);
        }
        Self::Framework(error)
    }

    /// The media library's error, when it refused a photo.
    #[must_use]
    pub fn media(&self) -> Option<&MediaError> {
        match self {
            Self::Media(error) => error.downcast_ref::<MediaError>(),
            _ => None,
        }
    }
}

/// The package error as a framework error, unwrapping a framework error it wrapped.
pub(crate) fn framework(error: ReviewsError) -> laravel::Error {
    match error {
        ReviewsError::Framework(inner) => inner,
        other => laravel::Error::from(other),
    }
}
