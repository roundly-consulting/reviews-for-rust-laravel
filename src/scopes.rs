//! The review orderings (the PHP `latestFirst` and `mostHelpful` scopes), as builder methods.

use laravel::context::Context;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::db::{self, Builder, Driver};

use crate::models::Review;

/// Orderings for a review query: `Review::query().latest_first()`.
pub trait ReviewQuery: Sized {
    /// Newest first: approved reviews by approval time, then the never-approved ones, each by
    /// creation time. The null check is spelled out, because the databases sort nulls
    /// differently.
    #[must_use]
    fn latest_first(self) -> Self;

    /// The best helpful score (helpful minus unhelpful votes) first, newest first among equals.
    /// The tallies are unsigned on MySQL, so they are cast to signed before subtracting.
    #[must_use]
    fn most_helpful(self) -> Self;
}

fn on_mysql() -> bool {
    Context::current().is_some()
        && db::default_connection()
            .is_ok_and(|connection| matches!(connection.driver(), Driver::MySql | Driver::MariaDb))
}

impl ReviewQuery for Builder<Review> {
    fn latest_first(self) -> Self {
        self.order_by(db::raw!("case when reviews.approved_at is null then 1 else 0 end").asc())
            .order_by(Review::approved_at.desc())
            .order_by(Review::created_at.desc())
    }

    fn most_helpful(self) -> Self {
        let score = if on_mysql() {
            "(cast(reviews.helpful_count as signed) - cast(reviews.unhelpful_count as signed))"
        } else {
            "(reviews.helpful_count - reviews.unhelpful_count)"
        };
        self.order_by(db::raw!(AssertSqlSafe(score)).desc())
            .order_by(Review::created_at.desc())
    }
}
