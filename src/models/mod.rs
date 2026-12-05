//! The package's models.

mod review;
mod review_vote;

pub use review::{Review, ReviewFactory};
pub use review_vote::{ReviewVote, ReviewVoteFactory};

use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

/// The morph name and integer key of `model`.
///
/// # Panics
///
/// When the key isn't an integer: a factory state is test code, and the reviews columns hold
/// integer keys.
fn parts(model: &ModelRef) -> (String, i64) {
    match model.id {
        RefKey::Int(id) => (model.kind.clone(), id),
        RefKey::String(ref id) => panic!("the reviews columns hold integer keys, [{}#{id}] given", model.kind),
    }
}
