//! The package's models.

mod review;
mod review_vote;

pub use review::{Review, ReviewFactory};
pub use review_vote::{ReviewVote, ReviewVoteFactory};

use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::keys::{self, HostKey};

/// The morph name and key of `model`.
///
/// # Panics
///
/// When the key isn't one this build stores ([`HostKey`]): a factory state is test code.
fn parts(model: &ModelRef) -> (String, HostKey) {
    match keys::parse(&model.id) {
        Some(id) => (model.kind.clone(), id),
        None => panic!(
            "the reviews columns hold {} keys, [{}#{}] given",
            keys::described(),
            model.kind,
            model.id
        ),
    }
}
