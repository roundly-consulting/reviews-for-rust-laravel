//! The input rules a create and an edit share (the PHP `ValidatesRating` and
//! `ValidatesReviewContent`).

use crate::config::ReviewsConfig;
use crate::error::ReviewsError;

/// A rating inside the configured range; `None` (a text-only review) always passes.
pub(crate) fn rating(rating: Option<i64>, config: &ReviewsConfig) -> Result<(), ReviewsError> {
    let Some(rating) = rating else {
        return Ok(());
    };
    let (min, max) = config.rating_range()?;
    if rating < min || rating > max {
        return Err(ReviewsError::InvalidRating {
            given: rating,
            min,
            max,
        });
    }
    Ok(())
}

/// A rating, or content beyond whitespace. Only checked: the text is stored as given.
pub(crate) fn content(rating: Option<i64>, content: Option<&str>) -> Result<(), ReviewsError> {
    if rating.is_none() && content.unwrap_or_default().trim().is_empty() {
        return Err(ReviewsError::Empty);
    }
    Ok(())
}
