//! The package's events, with the PHP twin's names and fields. Each runs its listeners where it
//! is dispatched, as PHP's synchronous events do: after the action's own write (and its
//! transaction) is done.

use laravel::event::Event;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::models::{Review, ReviewVote};

/// A review was written (approved or rejected ones also dispatch [`ReviewApproved`] or
/// [`ReviewRejected`] right after).
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct ReviewCreated {
    /// The review.
    pub review: Review,
}

/// A review was approved: by a moderator, on creation, or by re-moderation after an edit.
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct ReviewApproved {
    /// The review.
    pub review: Review,
}

/// A review was rejected.
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct ReviewRejected {
    /// The review.
    pub review: Review,
    /// Why, when a reason was given.
    pub reason: Option<String>,
}

/// A review was edited.
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct ReviewUpdated {
    /// The review, as saved.
    pub review: Review,
}

/// A review's verified flag changed.
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct ReviewVerified {
    /// The review.
    pub review: Review,
    /// The new flag.
    pub verified: bool,
}

/// An owner response was written.
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct ReviewResponded {
    /// The review answered.
    pub parent: Review,
    /// The response.
    pub response: Review,
}

/// A voter voted on a review (or flipped their vote).
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct ReviewVoted {
    /// The review, with its new tallies.
    pub review: Review,
    /// The vote.
    pub vote: ReviewVote,
}

/// A voter withdrew their vote.
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct ReviewVoteRemoved {
    /// The review, with its new tallies.
    pub review: Review,
    /// The voter.
    pub voter: ModelRef,
}

/// A review was deleted (soft).
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct ReviewDeleted {
    /// The review, trashed.
    pub review: Review,
}

/// A deleted review was restored. Rust only: the PHP twin's model fires Eloquent's `restored`.
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct ReviewRestored {
    /// The review.
    pub review: Review,
}

/// A review was deleted for good, with its owner responses and photos. Rust only: the PHP twin's
/// model fires Eloquent's `forceDeleted`.
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct ReviewForceDeleted {
    /// The review, as it was.
    pub review: Review,
}
