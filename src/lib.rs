//! # Reviews for Rust Laravel
//!
//! Ratings and reviews for any model: moderation (a word list or your own moderator), owner
//! responses, helpful votes, a verified flag, soft deletion, cached aggregate columns and review
//! photos through the media library. The Rust twin of `reviews-for-laravel`: same tables, same
//! rounding, same JSON.
//!
//! - [`reviews()`]: the [`ReviewsApi`] as registered in the container (the facade);
//! - [`about()`]: one subject's reads (summary, average, distribution) and its review builder;
//! - [`ReviewsManager`]: the contract's implementation, for dependency injection;
//! - [`ReviewsFake`]: a recording double for host tests;
//! - [`actions`]: the use cases themselves.
//!
//! Host models implement the traits:
//!
//! ```no_run
//! # use laravel::model::model;
//! use reviews_for_rust_laravel::{
//!     CanReview, CanVoteOnReviews, HasReviews, HostKey, MaintainsReviewAggregates, SoftDeletable,
//! };
//!
//! // `HostKey` is `i64`, or `Uuid` / `LowerUlid` with the `uuid-keys` / `ulid-keys` feature.
//! #[model]
//! pub struct Product {
//!     pub id: HostKey,
//!     #[default]
//!     pub reviews_count: i64,
//!     pub reviews_avg: Option<f64>,
//! }
//!
//! #[model]
//! pub struct User {
//!     pub id: HostKey,
//! }
//!
//! impl HasReviews for Product {}
//! impl MaintainsReviewAggregates for Product {}
//! impl SoftDeletable for Product {} // or `const DELETED_AT` for a soft-deleted model
//! impl CanReview for User {}
//! impl CanVoteOnReviews for User {}
//! ```

pub mod actions;
mod commands;
mod config;
mod contract;
pub mod data;
mod enums;
mod error;
pub mod events;
mod fake;
mod helper;
mod keys;
mod listeners;
mod manager;
mod models;
mod moderation;
mod photos;
mod php;
mod provider;
mod resources;
mod scopes;
mod support;
mod traits;

pub use config::{PhotoVisibility, ReviewsConfig};
pub use contract::ReviewsApi;
pub use data::{
    Distribution, Meta, ModerationOutcome, NewReview, PendingPhoto, RatingSummary, ReviewChanges, ReviewSubmission,
};
pub use enums::{ModerationDecision, ReviewStatus};
pub use error::ReviewsError;
pub use fake::{Recorded, RecordedCall, ReviewsFake};
pub use helper::{PendingReview, ReviewableScope, about, reviews};
pub use keys::{HostKey, host_key_type};
pub use manager::ReviewsManager;
pub use models::{Review, ReviewFactory, ReviewVote, ReviewVoteFactory};
pub use moderation::{NullModerator, ReviewModerator, WordListModerator};
pub use provider::ReviewsServiceProvider;
pub use resources::{AUTHOR_ROLE, PhotoResource, REVIEWABLE_ROLE, ReviewResource};
pub use scopes::ReviewQuery;
pub use traits::{CanReview, CanVoteOnReviews, HasReviews, MaintainsReviewAggregates};

// Hosts pass their models as `ModelRef`s, implement `ReviewModerator` (`async_trait`) and read the
// enums' labels (`Helpers`) without adding the toolkit or the enums crate themselves.
pub use enums_for_rust_laravel::Helpers;
pub use package_toolkit_for_rust_laravel::async_trait;
/// The host-model soft-delete hook a subject registered with
/// [`ReviewsServiceProvider::aggregates`] implements (`impl SoftDeletable for Product {}`).
pub use package_toolkit_for_rust_laravel::database::SoftDeletable;
pub use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

/// The translation namespace (`reviews::messages.…`).
pub const NAMESPACE: &str = "reviews";
