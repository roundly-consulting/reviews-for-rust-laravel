//! A recording test double for the API (the PHP `Reviews::fake()`).

use std::collections::BTreeMap;
use std::sync::Mutex;

use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::contract::ReviewsApi;
use crate::data::{NewReview, ReviewChanges};
use crate::error::ReviewsError;
use crate::manager::ReviewsManager;
use crate::models::{Review, ReviewVote};

/// What a recorded call did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Recorded {
    /// A review was written.
    Created,
    /// A review was approved.
    Approved,
    /// A review was rejected.
    Rejected,
    /// A review was edited.
    Updated,
    /// A review was deleted (soft).
    Deleted,
    /// A deleted review was restored.
    Restored,
    /// A review was deleted for good.
    ForceDeleted,
    /// An owner response was written (the party is the review answered).
    Responded,
    /// A vote was cast (the party is the voter).
    Voted,
    /// A vote was withdrawn (the party is the voter).
    VoteRemoved,
    /// A review was marked verified.
    Verified,
    /// A review was marked unverified.
    Unverified,
}

/// One recorded call: the review it produced (the response, for a response), and the other party
/// where there is one.
#[derive(Debug, Clone)]
pub struct RecordedCall {
    /// The review.
    pub review: Review,
    /// The voter, or the review a response answers.
    pub party: Option<ModelRef>,
}

/// The package's API for host tests: every call still runs against the database (a Rust fake
/// can't build model instances, so it forwards to the manager) and is recorded once it succeeds,
/// for the `assert_*` helpers. Like the PHP fake, a call that changed nothing (approving an
/// approved review, removing a vote that isn't there) is not recorded, so an assertion can't pass
/// over it; an edit that really flips the verified flag is also recorded as verified/unverified.
///
/// ```no_run
/// # use std::sync::Arc;
/// # use laravel::testing::prelude::*;
/// # use reviews_for_rust_laravel::{ReviewsApi, ReviewsFake};
/// # fn test(app: Application) {
/// let fake = Arc::new(ReviewsFake::new());
/// app.swap_as(fake.clone() as Arc<dyn ReviewsApi>);
/// // … run the code under test …
/// fake.assert_created_matching(|review, _| review.rating == Some(5));
/// # }
/// ```
#[derive(Debug, Default)]
pub struct ReviewsFake {
    manager: ReviewsManager,
    records: Mutex<BTreeMap<Recorded, Vec<RecordedCall>>>,
}

impl ReviewsFake {
    /// An empty fake.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn record(&self, kind: Recorded, review: &Review, party: Option<ModelRef>) {
        if let Ok(mut records) = self.records.lock() {
            records.entry(kind).or_default().push(RecordedCall {
                review: review.clone(),
                party,
            });
        }
    }

    /// The recorded calls of `kind`, in order.
    pub fn recorded(&self, kind: Recorded) -> Vec<RecordedCall> {
        self.records
            .lock()
            .map_or_default(|records| records.get(&kind).cloned().unwrap_or_default())
    }

    /// Asserts at least one call of `kind` was recorded.
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_recorded(&self, kind: Recorded) {
        assert!(
            !self.recorded(kind).is_empty(),
            "Expected a {kind:?} review call, but none were."
        );
    }

    /// Asserts a call of `kind` matching `check` (the review, and the voter or parent) was
    /// recorded.
    ///
    /// # Panics
    ///
    /// When none matches.
    #[track_caller]
    pub fn assert_recorded_matching(&self, kind: Recorded, check: impl Fn(&Review, Option<&ModelRef>) -> bool) {
        assert!(
            self.recorded(kind)
                .iter()
                .any(|call| check(&call.review, call.party.as_ref())),
            "Expected a {kind:?} review call matching the check, but none did."
        );
    }

    /// Asserts no call of `kind` was recorded.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_not_recorded(&self, kind: Recorded) {
        let count = self.recorded(kind).len();
        assert!(count == 0, "Expected no {kind:?} review call, but {count} were.");
    }

    /// Asserts a review was written (the PHP `assertReviewCreated`).
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_created(&self) {
        self.assert_recorded(Recorded::Created);
    }

    /// Asserts a review matching `check` was written.
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_created_matching(&self, check: impl Fn(&Review, Option<&ModelRef>) -> bool) {
        self.assert_recorded_matching(Recorded::Created, check);
    }

    /// Asserts no review was written (the PHP `assertNothingReviewed`).
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_reviewed(&self) {
        self.assert_not_recorded(Recorded::Created);
    }
}

#[async_trait]
impl ReviewsApi for ReviewsFake {
    async fn create(&self, input: NewReview) -> Result<Review, ReviewsError> {
        let review = self.manager.create(input).await?;
        self.record(Recorded::Created, &review, None);
        Ok(review)
    }

    async fn update(&self, review: &Review, changes: ReviewChanges) -> Result<Review, ReviewsError> {
        let before = review.verified;
        let updated = self.manager.update(review, changes).await?;
        self.record(Recorded::Updated, &updated, None);
        if updated.verified != before {
            let kind = if updated.verified {
                Recorded::Verified
            } else {
                Recorded::Unverified
            };
            self.record(kind, &updated, None);
        }
        Ok(updated)
    }

    async fn approve(&self, review: &Review) -> Result<Review, ReviewsError> {
        let changes = !review.is_approved();
        let approved = self.manager.approve(review).await?;
        if changes {
            self.record(Recorded::Approved, &approved, None);
        }
        Ok(approved)
    }

    async fn reject(&self, review: &Review, reason: Option<String>) -> Result<Review, ReviewsError> {
        let changes = !review.is_rejected();
        let rejected = self.manager.reject(review, reason).await?;
        if changes {
            self.record(Recorded::Rejected, &rejected, None);
        }
        Ok(rejected)
    }

    async fn delete(&self, review: &Review) -> Result<Review, ReviewsError> {
        let deleted = self.manager.delete(review).await?;
        self.record(Recorded::Deleted, &deleted, None);
        Ok(deleted)
    }

    async fn restore(&self, review: &Review) -> Result<Review, ReviewsError> {
        let changes = review.trashed();
        let restored = self.manager.restore(review).await?;
        if changes {
            self.record(Recorded::Restored, &restored, None);
        }
        Ok(restored)
    }

    async fn force_delete(&self, review: &Review) -> Result<(), ReviewsError> {
        self.manager.force_delete(review).await?;
        self.record(Recorded::ForceDeleted, review, None);
        Ok(())
    }

    async fn respond(
        &self,
        review: &Review,
        author: &ModelRef,
        content: String,
        title: Option<String>,
    ) -> Result<Review, ReviewsError> {
        let response = self.manager.respond(review, author, content, title).await?;
        self.record(Recorded::Responded, &response, Some(review.model_ref()));
        Ok(response)
    }

    async fn vote(&self, review: &Review, voter: &ModelRef, helpful: bool) -> Result<ReviewVote, ReviewsError> {
        let vote = self.manager.vote(review, voter, helpful).await?;
        let counted = fresh(review).await?;
        self.record(Recorded::Voted, &counted, Some(voter.clone()));
        Ok(vote)
    }

    async fn remove_vote(&self, review: &Review, voter: &ModelRef) -> Result<bool, ReviewsError> {
        let removed = self.manager.remove_vote(review, voter).await?;
        if removed {
            let counted = fresh(review).await?;
            self.record(Recorded::VoteRemoved, &counted, Some(voter.clone()));
        }
        Ok(removed)
    }

    async fn verify(&self, review: &Review) -> Result<Review, ReviewsError> {
        let changes = !review.verified;
        let verified = self.manager.verify(review).await?;
        if changes {
            self.record(Recorded::Verified, &verified, None);
        }
        Ok(verified)
    }

    async fn unverify(&self, review: &Review) -> Result<Review, ReviewsError> {
        let changes = review.verified;
        let unverified = self.manager.unverify(review).await?;
        if changes {
            self.record(Recorded::Unverified, &unverified, None);
        }
        Ok(unverified)
    }

    async fn recount(&self, subject: &ModelRef) -> Result<bool, ReviewsError> {
        self.manager.recount(subject).await
    }

    async fn recount_all(&self, morph: &str) -> Result<Option<u64>, ReviewsError> {
        self.manager.recount_all(morph).await
    }
}

/// `review` as stored now, with the vote counts a vote just changed (as `ReviewVoted` carries them).
async fn fresh(review: &Review) -> Result<Review, ReviewsError> {
    Ok(Review::find(review.id).await?.unwrap_or_else(|| review.clone()))
}
