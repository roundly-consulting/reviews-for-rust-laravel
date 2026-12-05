//! The package's models.

mod review;
mod review_vote;

pub use review::{Review, ReviewFactory};
pub use review_vote::{ReviewVote, ReviewVoteFactory};

use package_toolkit_for_rust_laravel::reference::ModelRef;

/// The morph name and integer key of `model`.
///
/// # Panics
///
/// When the key isn't an integer: a factory state is test code, and the reviews columns hold
/// integer keys.
fn parts(model: &ModelRef) -> (String, i64) {
    match model.int_key() {
        Some(id) => (model.kind.clone(), id),
        None => panic!(
            "the reviews columns hold integer keys, [{}#{}] given",
            model.kind, model.id
        ),
    }
}
