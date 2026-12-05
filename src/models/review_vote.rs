use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

/// One voter's helpful (or unhelpful) vote on a review (`review_votes`); one per voter per
/// review, re-voting flips it.
#[model]
pub struct ReviewVote {
    /// The key.
    pub id: i64,
    /// The review.
    pub review_id: i64,
    /// The voter's morph name.
    pub voter_type: Option<String>,
    /// The voter's key.
    pub voter_id: Option<i64>,
    /// `true` for helpful, `false` for unhelpful.
    pub helpful: bool,
    /// When it was cast.
    pub created_at: Option<Timestamp>,
    /// When it last flipped.
    pub updated_at: Option<Timestamp>,
}

impl ReviewVote {
    /// The voter.
    #[must_use]
    pub fn voter(&self) -> Option<ModelRef> {
        match (&self.voter_type, self.voter_id) {
            (Some(kind), Some(id)) => Some(ModelRef::new(kind.clone(), RefKey::Int(id))),
            _ => None,
        }
    }
}

/// Builds votes: helpful (the PHP `ReviewVoteFactory`). Point it at a review (required: the
/// default key 0 matches none) and a voter with [`for_review`](Self::for_review) and
/// [`by_voter`](Self::by_voter).
#[factory(ReviewVote)]
pub struct ReviewVoteFactory;

impl ReviewVoteFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<ReviewVote> {
        create!(ReviewVote {
            review_id: 0,
            helpful: true
        })
    }

    /// Helpful.
    #[must_use]
    pub fn helpful(self) -> Self {
        self.state(|vote, _| vote.helpful(true))
    }

    /// Unhelpful.
    #[must_use]
    pub fn unhelpful(self) -> Self {
        self.state(|vote, _| vote.helpful(false))
    }

    /// On the review keyed `review`.
    #[must_use]
    pub fn for_review(self, review: i64) -> Self {
        self.state(move |vote, _| vote.review_id(review))
    }

    /// Cast by `voter`.
    ///
    /// # Panics
    ///
    /// When the reference has a non-integer key (the reviews columns hold integers).
    #[must_use]
    pub fn by_voter(self, voter: &ModelRef) -> Self {
        let (kind, id) = super::parts(voter);
        self.state(move |vote, _| vote.voter_type(Some(kind.clone())).voter_id(Some(id)))
    }
}
