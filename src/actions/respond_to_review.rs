use laravel::model::create;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::now;
use crate::enums::ReviewStatus;
use crate::error::ReviewsError;
use crate::events::ReviewResponded;
use crate::models::Review;
use crate::support::hosts::key;

/// Writes an owner response to a review (the PHP `RespondToReview`): an approved review row with
/// no rating, tied to the review and its subject. Dispatches [`ReviewResponded`].
#[derive(Debug, Clone, Copy, Default)]
pub struct RespondToReview;

impl RespondToReview {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Answers `parent` as `author`; the response.
    ///
    /// # Errors
    ///
    /// `UnsupportedKey` for a non-integer author key, or a database error.
    pub async fn execute(
        &self,
        parent: &Review,
        author: &ModelRef,
        content: String,
        title: Option<String>,
    ) -> Result<Review, ReviewsError> {
        let author_id = key(author)?;
        let (reviewable_type, reviewable_id) = if parent.reviewable_type.is_some() {
            (parent.reviewable_type.clone(), parent.reviewable_id)
        } else {
            (None, None)
        };
        let response = create!(Review {
            parent_id: Some(parent.id),
            reviewable_type: reviewable_type,
            reviewable_id: reviewable_id,
            author_type: Some(author.kind.clone()),
            author_id: Some(author_id),
            title: title,
            content: Some(content),
            rating: None::<i64>,
            status: ReviewStatus::Approved,
            approved_at: Some(now()),
        })
        .await?;
        ReviewResponded {
            parent: parent.clone(),
            response: response.clone(),
        }
        .dispatch()
        .await?;
        Ok(response)
    }
}
