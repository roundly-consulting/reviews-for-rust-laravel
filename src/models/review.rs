use laravel::db::{Condition, col};
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

use crate::data::Meta;
use crate::enums::ReviewStatus;
use crate::error::ReviewsError;
use crate::keys::{self, HostKey};
use crate::models::ReviewVote;

/// A review of a host model, or an owner response to one (`parent_id` set): who wrote it, what
/// about, its rating and text, its moderation status and helpful tallies. Soft-deleted like the
/// PHP twin's: `Review::query()` sees every row, [`Review::kept`] is the live-rows filter.
///
/// Stored in the media library under the morph name `review`: a review owns its photos.
#[model(morph = "review")]
pub struct Review {
    /// The key.
    pub id: i64,
    /// The review this owner response answers.
    pub parent_id: Option<i64>,
    /// The subject's morph name.
    pub reviewable_type: Option<String>,
    /// The subject's key.
    pub reviewable_id: Option<HostKey>,
    /// The author's morph name.
    pub author_type: Option<String>,
    /// The author's key.
    pub author_id: Option<HostKey>,
    /// The rating; `None` for a text-only review or a response.
    pub rating: Option<i64>,
    /// Where it is in moderation.
    #[default]
    pub status: ReviewStatus,
    /// A verified purchase or reviewer.
    #[default]
    pub verified: bool,
    /// The title.
    pub title: Option<String>,
    /// The text, stored exactly as given.
    pub content: Option<String>,
    /// Free-form data (`rejection_reason` while rejected with a reason).
    pub meta: Option<Meta>,
    /// Helpful votes.
    #[default]
    pub helpful_count: i64,
    /// Unhelpful votes.
    #[default]
    pub unhelpful_count: i64,
    /// When it was (last) approved.
    pub approved_at: Option<Timestamp>,
    /// When it was written.
    pub created_at: Option<Timestamp>,
    /// When it last changed.
    pub updated_at: Option<Timestamp>,
    /// When it was deleted (soft).
    pub deleted_at: Option<Timestamp>,
}

fn reference(kind: Option<&String>, id: Option<HostKey>) -> Option<ModelRef> {
    match (kind, id) {
        (Some(kind), Some(id)) => Some(ModelRef::new(kind.clone(), id)),
        _ => None,
    }
}

impl Review {
    /// Live rows: `deleted_at IS NULL` (the PHP `SoftDeletes` scope).
    #[must_use]
    pub fn kept() -> Condition {
        col("reviews.deleted_at").is_null()
    }

    /// Deleted rows only (the PHP `onlyTrashed()`).
    #[must_use]
    pub fn only_trashed() -> Condition {
        col("reviews.deleted_at").is_not_null()
    }

    /// Approved reviews.
    #[must_use]
    pub fn approved() -> Condition {
        Self::status.eq(ReviewStatus::Approved)
    }

    /// Pending reviews.
    #[must_use]
    pub fn pending() -> Condition {
        Self::status.eq(ReviewStatus::Pending)
    }

    /// Rejected reviews.
    #[must_use]
    pub fn rejected() -> Condition {
        Self::status.eq(ReviewStatus::Rejected)
    }

    /// Reviews with a rating.
    #[must_use]
    pub fn rated() -> Condition {
        Self::rating.is_not_null()
    }

    /// Reviews rated exactly `rating`.
    #[must_use]
    pub fn with_rating_of(rating: i64) -> Condition {
        Self::rating.eq(Some(rating))
    }

    /// Reviews rated `rating` or more.
    #[must_use]
    pub fn min_rating(rating: i64) -> Condition {
        Self::rating.ge(Some(rating))
    }

    /// Verified reviews (the PHP `verified` scope).
    #[must_use]
    pub fn only_verified() -> Condition {
        Self::verified.eq(true)
    }

    /// Unverified reviews (the PHP `unverified` scope).
    #[must_use]
    pub fn only_unverified() -> Condition {
        Self::verified.eq(false)
    }

    /// Reviews, not owner responses.
    #[must_use]
    pub fn top_level() -> Condition {
        Self::parent_id.is_null()
    }

    /// Owner responses only.
    #[must_use]
    pub fn responses() -> Condition {
        Self::parent_id.is_not_null()
    }

    /// Written by `author`. A key this build doesn't store, or a non-canonical spelling of one
    /// (`"05"`), matches nothing.
    #[must_use]
    pub fn authored_by(author: &ModelRef) -> Condition {
        match keys::parse(&author.id) {
            Some(id) => Self::author_type.eq(Some(author.kind.clone())) & Self::author_id.eq(Some(id)),
            None => laravel::db::any(Vec::<Condition>::new()),
        }
    }

    /// About `reviewable` (the PHP `for` scope). A key this build doesn't store matches nothing.
    #[must_use]
    pub fn about(reviewable: &ModelRef) -> Condition {
        match keys::parse(&reviewable.id) {
            Some(id) => Self::reviewable_type.eq(Some(reviewable.kind.clone())) & Self::reviewable_id.eq(Some(id)),
            None => laravel::db::any(Vec::<Condition>::new()),
        }
    }

    /// Owner responses to the review keyed `parent`.
    #[must_use]
    pub fn answering(parent: i64) -> Condition {
        Self::parent_id.eq(Some(parent))
    }

    /// The subject.
    #[must_use]
    pub fn reviewable(&self) -> Option<ModelRef> {
        reference(self.reviewable_type.as_ref(), self.reviewable_id)
    }

    /// The author.
    #[must_use]
    pub fn author(&self) -> Option<ModelRef> {
        reference(self.author_type.as_ref(), self.author_id)
    }

    /// This review as a host-model reference (`review`, its key): what the media library stores.
    #[must_use]
    pub fn model_ref(&self) -> ModelRef {
        ModelRef::new(<Self as laravel::model::Model>::META.morph, RefKey::Int(self.id))
    }

    /// Helpful minus unhelpful votes.
    #[must_use]
    pub fn helpful_score(&self) -> i64 {
        self.helpful_count - self.unhelpful_count
    }

    /// Whether it is an owner response.
    #[must_use]
    pub fn is_response(&self) -> bool {
        self.parent_id.is_some()
    }

    /// Whether it is pending.
    #[must_use]
    pub fn is_pending(&self) -> bool {
        self.status.is_pending()
    }

    /// Whether it is approved.
    #[must_use]
    pub fn is_approved(&self) -> bool {
        self.status.is_approved()
    }

    /// Whether it is rejected.
    #[must_use]
    pub fn is_rejected(&self) -> bool {
        self.status.is_rejected()
    }

    /// Whether it was deleted (soft).
    #[must_use]
    pub fn trashed(&self) -> bool {
        self.deleted_at.is_some()
    }

    /// The rejection reason, while rejected with one.
    #[must_use]
    pub fn rejection_reason(&self) -> Option<&str> {
        self.meta.as_ref()?.get("rejection_reason")?.as_str()
    }

    /// The review this owner response answers (deleted ones included).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn parent(&self) -> Result<Option<Self>, ReviewsError> {
        match self.parent_id {
            Some(parent) => Ok(Self::query().filter(Self::id.eq(parent)).first().await?),
            None => Ok(None),
        }
    }

    /// The live owner responses to this review, oldest first.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn responses_of(&self) -> Result<Vec<Self>, ReviewsError> {
        Ok(Self::query()
            .filter(Self::answering(self.id) & Self::kept())
            .order_by(Self::id.asc())
            .get()
            .await?)
    }

    /// The votes on this review, oldest first.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn votes(&self) -> Result<Vec<ReviewVote>, ReviewsError> {
        Ok(ReviewVote::query()
            .filter(ReviewVote::review_id.eq(self.id))
            .order_by(ReviewVote::id.asc())
            .get()
            .await?)
    }
}

/// Builds reviews: pending, unverified, titled, with a rating in the configured range (the PHP
/// `ReviewFactory`). Point it at a subject and an author with
/// [`for_reviewable`](Self::for_reviewable) and [`by_author`](Self::by_author).
#[factory(Review)]
pub struct ReviewFactory;

impl ReviewFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Review> {
        let (min, max) = crate::config::ReviewsConfig::current().rating_range().unwrap_or((1, 5));
        create!(Review {
            title: Some(fake.words(3)),
            content: Some(fake.sentence()),
            rating: Some(fake.number(min..=max)),
            status: ReviewStatus::Pending,
            verified: false,
        })
    }

    /// Verified.
    #[must_use]
    pub fn verified(self) -> Self {
        self.state(|review, _| review.verified(true))
    }

    /// Unverified.
    #[must_use]
    pub fn unverified(self) -> Self {
        self.state(|review, _| review.verified(false))
    }

    /// An owner response to `parent`: no rating, the parent's subject.
    #[must_use]
    pub fn response(self, parent: &Review) -> Self {
        let (id, kind, subject) = (parent.id, parent.reviewable_type.clone(), parent.reviewable_id);
        self.state(move |review, _| {
            review
                .parent_id(Some(id))
                .rating(None::<i64>)
                .reviewable_type(kind.clone())
                .reviewable_id(subject)
        })
    }

    /// With `helpful` and `unhelpful` votes counted.
    #[must_use]
    pub fn helpful_votes(self, helpful: i64, unhelpful: i64) -> Self {
        self.state(move |review, _| review.helpful_count(helpful).unhelpful_count(unhelpful))
    }

    /// Pending.
    #[must_use]
    pub fn pending(self) -> Self {
        self.state(|review, _| review.status(ReviewStatus::Pending).approved_at(None::<Timestamp>))
    }

    /// Approved now.
    #[must_use]
    pub fn approved(self) -> Self {
        self.state(|review, _| {
            review
                .status(ReviewStatus::Approved)
                .approved_at(Some(crate::actions::now()))
        })
    }

    /// Rejected.
    #[must_use]
    pub fn rejected(self) -> Self {
        self.state(|review, _| review.status(ReviewStatus::Rejected).approved_at(None::<Timestamp>))
    }

    /// Rated `rating`.
    #[must_use]
    pub fn rating(self, rating: i64) -> Self {
        self.state(move |review, _| review.rating(Some(rating)))
    }

    /// Without a rating.
    #[must_use]
    pub fn without_rating(self) -> Self {
        self.state(|review, _| review.rating(None::<i64>))
    }

    /// About `reviewable`.
    ///
    /// # Panics
    ///
    /// When the reference's key isn't one this build stores ([`HostKey`]).
    #[must_use]
    pub fn for_reviewable(self, reviewable: &ModelRef) -> Self {
        let (kind, id) = super::parts(reviewable);
        self.state(move |review, _| review.reviewable_type(Some(kind.clone())).reviewable_id(Some(id)))
    }

    /// Written by `author`.
    ///
    /// # Panics
    ///
    /// When the reference's key isn't one this build stores.
    #[must_use]
    pub fn by_author(self, author: &ModelRef) -> Self {
        let (kind, id) = super::parts(author);
        self.state(move |review, _| review.author_type(Some(kind.clone())).author_id(Some(id)))
    }
}
