//! The one moderation pipeline (the PHP `ModerateReview`).

use std::sync::Arc;

use laravel::time::Timestamp;

use crate::config::ReviewsConfig;
use crate::data::{Meta, ModerationOutcome, ReviewSubmission};
use crate::enums::ReviewStatus;
use crate::error::ReviewsError;
use crate::moderation::{NullModerator, ReviewModerator};

/// Where moderation left a review: its status, approval stamp and meta.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Settled {
    pub status: ReviewStatus,
    pub approved_at: Option<Timestamp>,
    pub meta: Option<Meta>,
    pub outcome: ModerationOutcome,
}

/// Settles the status of a review whose rating or text was just written: `approve`
/// short-circuits the moderator (a forced approval or auto-approve); otherwise the bound
/// moderator decides, and an undecided outcome lands on `undecided`, or the default status.
///
/// An approval keeps an existing `approved_at` (an approved review that stays approved was not
/// approved again) and stamps a fresh one otherwise; every other status clears it. A rejection
/// with a reason stores it under `meta.rejection_reason`.
pub(crate) async fn settle(
    submission: &ReviewSubmission,
    approved_at: Option<Timestamp>,
    approve: bool,
    undecided: Option<ReviewStatus>,
    config: &ReviewsConfig,
) -> Result<Settled, ReviewsError> {
    let outcome = if approve {
        ModerationOutcome::approve()
    } else {
        moderator().await.moderate(submission).await
    };
    let mut meta = submission.meta.clone();
    let status = if outcome.decision.is_approve() {
        ReviewStatus::Approved
    } else if outcome.decision.is_reject() {
        if let Some(reason) = &outcome.reason {
            let mut stored = meta.unwrap_or_default();
            stored
                .0
                .insert("rejection_reason".to_owned(), serde_json::Value::String(reason.clone()));
            meta = Some(stored);
        }
        ReviewStatus::Rejected
    } else {
        match undecided {
            Some(status) => status,
            None => config.default_status()?,
        }
    };
    let approved_at = if status.is_approved() {
        Some(approved_at.unwrap_or_else(super::now))
    } else {
        None
    };
    Ok(Settled {
        status,
        approved_at,
        meta,
        outcome,
    })
}

/// The bound moderator; the null one before the provider bound any.
async fn moderator() -> Arc<dyn ReviewModerator> {
    match package_toolkit_for_rust_laravel::app::resolve::<dyn ReviewModerator>().await {
        Ok(moderator) => moderator.into(),
        Err(_) => Arc::new(NullModerator),
    }
}
