//! The traits host models implement: a reviewed subject ([`HasReviews`]), one that keeps cached
//! aggregate columns ([`MaintainsReviewAggregates`]), an author ([`CanReview`]) and a voter
//! ([`CanVoteOnReviews`]). One model may implement several. Every write goes through
//! [`reviews()`](crate::reviews), so a fake sees each call.

use laravel::db::Builder;
use laravel::model::Model;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::data::{Distribution, RatingSummary};
use crate::error::ReviewsError;
use crate::helper::{PendingReview, about, api};
use crate::keys::{self, HostKey};
use crate::models::{Review, ReviewVote};

fn reference<M: Model<Key = HostKey>>(model: &M) -> ModelRef {
    ModelRef::new(M::META.morph, *M::META.key.get(model))
}

/// A host model that gets reviewed (a product, a venue).
pub trait HasReviews: Model<Key = HostKey> + Send + Sync + 'static {
    /// Every review of it, owner responses included (deleted ones excluded).
    fn reviews(&self) -> Builder<Review> {
        let me = reference(self);
        Review::query().filter(Review::about(&me) & Review::kept())
    }

    /// Its reviews, without the owner responses.
    fn top_level_reviews(&self) -> Builder<Review> {
        self.reviews().filter(Review::top_level())
    }

    /// Its approved reviews.
    fn approved_reviews(&self) -> Builder<Review> {
        self.top_level_reviews().filter(Review::approved())
    }

    /// The average approved rating; `None` without one.
    fn average_rating(&self) -> impl Future<Output = Result<Option<f64>, ReviewsError>> + Send {
        let scope = about(reference(self));
        async move { scope.average().await }
    }

    /// How many reviews it has, whatever their status.
    fn review_count(&self) -> impl Future<Output = Result<u64, ReviewsError>> + Send {
        let query = self.top_level_reviews();
        async move { Ok(query.count().await?) }
    }

    /// How many approved reviews it has.
    fn approved_review_count(&self) -> impl Future<Output = Result<u64, ReviewsError>> + Send {
        let scope = about(reference(self));
        async move { scope.count().await }
    }

    /// Approved reviews per rating, highest first.
    fn rating_distribution(&self) -> impl Future<Output = Result<Distribution, ReviewsError>> + Send {
        let scope = about(reference(self));
        async move { scope.distribution().await }
    }

    /// The rating summary: average, count, distribution and photo counts.
    fn rating_summary(&self) -> impl Future<Output = Result<RatingSummary, ReviewsError>> + Send {
        let scope = about(reference(self));
        async move { scope.summary().await }
    }

    /// Starts a review of it by `author`.
    fn add_review(&self, author: ModelRef) -> PendingReview {
        about(reference(self)).by(author)
    }
}

/// A reviewed host model that keeps `reviews_count` / `reviews_avg` columns in sync. Register it
/// with [`ReviewsServiceProvider::aggregates`](crate::ReviewsServiceProvider::aggregates) and
/// switch `REVIEWS_CACHE_AGGREGATES` on: every write that moves a rating recounts it.
///
/// Add the columns with a migration of your own (the PHP twin's published stub):
/// `table.integer("reviews_count").unsigned().default("0")` and
/// `table.decimal("reviews_avg", 8, 4).nullable()`.
pub trait MaintainsReviewAggregates: HasReviews {
    /// The count column.
    const COUNT_COLUMN: &'static str = "reviews_count";

    /// The average column.
    const AVG_COLUMN: &'static str = "reviews_avg";

    /// Rebuilds its aggregate columns now: whether its model is registered.
    fn recount_reviews(&self) -> impl Future<Output = Result<bool, ReviewsError>> + Send {
        let me = reference(self);
        async move { api().await?.recount(&me).await }
    }
}

/// A host model that writes reviews (a user). Register it with
/// [`ReviewsServiceProvider::author`](crate::ReviewsServiceProvider::author) when
/// `REVIEWS_ONE_PER_AUTHOR` is on: the rule locks the author's row.
pub trait CanReview: Model<Key = HostKey> + Send + Sync + 'static {
    /// The reviews it wrote, owner responses included (deleted ones excluded).
    fn reviews_authored(&self) -> Builder<Review> {
        let me = reference(self);
        Review::query().filter(Review::authored_by(&me) & Review::kept())
    }

    /// Whether it reviewed `reviewable`.
    fn has_reviewed(&self, reviewable: &ModelRef) -> impl Future<Output = Result<bool, ReviewsError>> + Send {
        let query = self
            .reviews_authored()
            .filter(Review::top_level() & Review::about(reviewable));
        async move { Ok(query.exists().await?) }
    }

    /// Its review of `reviewable`, if any.
    fn review_for(&self, reviewable: &ModelRef) -> impl Future<Output = Result<Option<Review>, ReviewsError>> + Send {
        let query = self
            .reviews_authored()
            .filter(Review::top_level() & Review::about(reviewable))
            .order_by(Review::id.asc());
        async move { Ok(query.first().await?) }
    }
}

/// A host model that votes reviews helpful or not.
pub trait CanVoteOnReviews: Model<Key = HostKey> + Send + Sync + 'static {
    /// Votes `review` helpful (or not); voting again flips the vote.
    fn vote_on(&self, review: &Review, helpful: bool) -> impl Future<Output = Result<ReviewVote, ReviewsError>> + Send {
        let (me, review) = (reference(self), review.clone());
        async move { api().await?.vote(&review, &me, helpful).await }
    }

    /// Withdraws its vote on `review`: whether there was one.
    fn remove_vote_from(&self, review: &Review) -> impl Future<Output = Result<bool, ReviewsError>> + Send {
        let (me, review) = (reference(self), review.clone());
        async move { api().await?.remove_vote(&review, &me).await }
    }

    /// Whether it voted on `review`.
    fn has_voted_on(&self, review: &Review) -> impl Future<Output = Result<bool, ReviewsError>> + Send {
        let query = votes_by(&reference(self), review.id);
        async move { Ok(query.exists().await?) }
    }

    /// Whether it voted `review` helpful.
    fn voted_helpful_on(&self, review: &Review) -> impl Future<Output = Result<bool, ReviewsError>> + Send {
        let query = votes_by(&reference(self), review.id).filter(ReviewVote::helpful.eq(true));
        async move { Ok(query.exists().await?) }
    }
}

fn votes_by(voter: &ModelRef, review: i64) -> Builder<ReviewVote> {
    let of_review = ReviewVote::review_id.eq(review) & ReviewVote::voter_type.eq(Some(voter.kind.clone()));
    match keys::parse(&voter.id) {
        Some(id) => ReviewVote::query().filter(of_review & ReviewVote::voter_id.eq(Some(id))),
        // A key the columns can't hold matches no vote.
        None => ReviewVote::query().filter(of_review & laravel::db::any(Vec::<laravel::db::Condition>::new())),
    }
}

impl Review {
    /// Writes an owner response to it.
    ///
    /// # Errors
    ///
    /// As [`ReviewsApi::respond`](crate::ReviewsApi::respond).
    pub async fn respond(
        &self,
        author: &ModelRef,
        content: impl Into<String>,
        title: Option<String>,
    ) -> Result<Self, ReviewsError> {
        api().await?.respond(self, author, content.into(), title).await
    }

    /// Marks it verified; the review as saved.
    ///
    /// # Errors
    ///
    /// As [`ReviewsApi::verify`](crate::ReviewsApi::verify).
    pub async fn mark_verified(&self) -> Result<Self, ReviewsError> {
        api().await?.verify(self).await
    }

    /// Marks it unverified; the review as saved.
    ///
    /// # Errors
    ///
    /// As [`ReviewsApi::unverify`](crate::ReviewsApi::unverify).
    pub async fn mark_unverified(&self) -> Result<Self, ReviewsError> {
        api().await?.unverify(self).await
    }
}
