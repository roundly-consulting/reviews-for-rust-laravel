//! The JSON shape the PHP twin's `ReviewResource` sends. Authors and subjects render through the
//! toolkit's reference renderer (roles `reviews.author` and `reviews.reviewable`): `{id, type}`
//! with the morph name by default, never a type path; a host swaps in its own renderer to add a
//! name or an avatar.

use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::{self, ModelRef};
use serde::Serialize;
use serde_json::Value;

use crate::enums::ReviewStatus;
use crate::error::ReviewsError;
use crate::models::Review;

/// The reference role authors render with.
pub const AUTHOR_ROLE: &str = "reviews.author";

/// The reference role subjects render with.
pub const REVIEWABLE_ROLE: &str = "reviews.reviewable";

/// One photo: its key, its URL (signed for a private photo) and its `srcset`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PhotoResource {
    /// The media key.
    pub id: i64,
    /// The original's URL.
    pub url: String,
    /// The responsive `srcset`; empty before the widths are generated.
    pub srcset: String,
}

/// One review (or owner response), as the API sends it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReviewResource {
    /// The key.
    pub id: i64,
    /// The review an owner response answers.
    pub parent_id: Option<i64>,
    /// The rating.
    pub rating: Option<i64>,
    /// The moderation status.
    pub status: ReviewStatus,
    /// Verified.
    pub verified: bool,
    /// The title.
    pub title: Option<String>,
    /// The text.
    pub content: Option<String>,
    /// Helpful votes.
    pub helpful_count: i64,
    /// Unhelpful votes.
    pub unhelpful_count: i64,
    /// Helpful minus unhelpful.
    pub helpful_score: i64,
    /// The author, rendered.
    pub author: Option<Value>,
    /// The subject, rendered.
    pub reviewable: Option<Value>,
    /// The owner responses, with [`with_responses`](Self::with_responses).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub responses: Option<Vec<ReviewResource>>,
    /// The photos.
    pub photos: Vec<PhotoResource>,
    /// When it was written.
    pub created_at: Option<String>,
    /// When it last changed.
    pub updated_at: Option<String>,
    /// When it was approved.
    pub approved_at: Option<String>,
}

/// Carbon's `toIso8601String()` in UTC: `2026-01-02T03:04:05+00:00`.
fn iso(moment: Option<Timestamp>) -> Option<String> {
    moment.map(|moment| moment.strftime("%Y-%m-%dT%H:%M:%S+00:00").to_string())
}

async fn rendered(role: &str, references: Vec<Option<ModelRef>>) -> Result<Vec<Option<Value>>, ReviewsError> {
    let present: Vec<ModelRef> = references.iter().flatten().cloned().collect();
    let mut values = reference::render(role, &present).await?.into_iter();
    Ok(references
        .into_iter()
        .map(|reference| reference.and_then(|_| values.next()))
        .collect())
}

impl ReviewResource {
    /// The resource of `review`, without its responses.
    ///
    /// # Errors
    ///
    /// When the reference renderer or a photo URL fails.
    pub async fn new(review: &Review) -> Result<Self, ReviewsError> {
        let author = match review.author() {
            Some(author) => Some(reference::render_one(AUTHOR_ROLE, &author).await?),
            None => None,
        };
        let reviewable = match review.reviewable() {
            Some(reviewable) => Some(reference::render_one(REVIEWABLE_ROLE, &reviewable).await?),
            None => None,
        };
        Self::build(review, author, reviewable).await
    }

    /// The resource of `review` with its live owner responses (the PHP `with('responses')`).
    ///
    /// # Errors
    ///
    /// When a query, the reference renderer or a photo URL fails.
    pub async fn with_responses(review: &Review) -> Result<Self, ReviewsError> {
        let mut resource = Self::new(review).await?;
        resource.responses = Some(Self::collection(&review.responses_of().await?).await?);
        Ok(resource)
    }

    /// The resources of `reviews`, rendering the authors and the subjects one batch per role.
    ///
    /// # Errors
    ///
    /// When the reference renderer or a photo URL fails.
    pub async fn collection(reviews: &[Review]) -> Result<Vec<Self>, ReviewsError> {
        let authors = rendered(AUTHOR_ROLE, reviews.iter().map(Review::author).collect()).await?;
        let subjects = rendered(REVIEWABLE_ROLE, reviews.iter().map(Review::reviewable).collect()).await?;
        let mut resources = Vec::with_capacity(reviews.len());
        for ((review, author), reviewable) in reviews.iter().zip(authors).zip(subjects) {
            resources.push(Self::build(review, author, reviewable).await?);
        }
        Ok(resources)
    }

    async fn build(review: &Review, author: Option<Value>, reviewable: Option<Value>) -> Result<Self, ReviewsError> {
        let mut photos = Vec::new();
        for media in review.photos().await? {
            photos.push(PhotoResource {
                id: media.id,
                url: review.photo_url(&media, "").await?,
                srcset: review.photo_srcset(&media).await?,
            });
        }
        Ok(Self {
            id: review.id,
            parent_id: review.parent_id,
            rating: review.rating,
            status: review.status,
            verified: review.verified,
            title: review.title.clone(),
            content: review.content.clone(),
            helpful_count: review.helpful_count,
            unhelpful_count: review.unhelpful_count,
            helpful_score: review.helpful_score(),
            author,
            reviewable,
            responses: None,
            photos,
            created_at: iso(review.created_at),
            updated_at: iso(review.updated_at),
            approved_at: iso(review.approved_at),
        })
    }
}
