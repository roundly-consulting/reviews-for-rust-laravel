//! Cached aggregate columns on a host subject (the PHP `MaintainsReviewAggregates::recountReviews`
//! and `reviews:recount`).

use std::pin::Pin;

use laravel::db::{self, Values, col};
use laravel::model::Model;
use package_toolkit_for_rust_laravel::database::{self, SoftDeletable};

use crate::keys::HostKey;
use crate::models::Review;
use crate::php::pdo_float;
use crate::traits::MaintainsReviewAggregates;

type Boxed<T> = Pin<Box<dyn Future<Output = laravel::Result<T>> + Send>>;

/// Rows per recount batch.
const CHUNK: u64 = 100;

fn key_column<M: Model>() -> String {
    format!("{}.{}", M::META.table, M::META.key.name())
}

/// Recounts the row keyed `id` of `M`: its approved, live, top-level reviews' count and average.
///
/// In one transaction: the subject's row lock first (concurrent recounts of one subject
/// serialise, so the last committed write wins with the latest data), then a shared lock on the
/// approved reviews it reads (a concurrent approval waits for the read instead of slipping past
/// it). The average is stored as the PHP twin's PDO binds it: 14 significant digits.
///
/// The transaction, the lock and the write run on the subject's own connection (PHP
/// `$this->getConnection()`), so a subject on a non-default connection still serialises and is
/// written where it lives. The reviews are read on the `Review` model's connection, as in PHP.
pub(crate) async fn recount<M: MaintainsReviewAggregates>(id: HostKey) -> laravel::Result<()> {
    let connection = match M::META.connection {
        Some(name) => db::connection(name)?,
        None => db::default_connection()?,
    };
    connection
        .transaction(async |_tx| {
            database::query::<M>()
                .filter(col(key_column::<M>()).eq(id))
                .lock_for_update()
                .first()
                .await?;
            let approved = || {
                Review::query()
                    .filter(
                        Review::top_level()
                            & Review::kept()
                            & Review::approved()
                            & Review::reviewable_type.eq(Some(M::META.morph.to_owned()))
                            & Review::reviewable_id.eq(Some(id)),
                    )
                    .select_column("rating")
                    .shared_lock()
            };
            let count = db::table(db::sub(approved(), "approved_reviews")).count().await?;
            let average = db::table(db::sub(approved(), "approved_reviews"))
                .avg("rating")
                .await?
                .map(pdo_float);
            connection
                .table(M::META.table)
                .filter(col(M::META.key.name()).eq(id))
                .update(
                    Values::new()
                        .set(M::COUNT_COLUMN, i64::try_from(count).unwrap_or(i64::MAX))
                        .set(M::AVG_COLUMN, average),
                )
                .await?;
            Ok(())
        })
        .await
}

pub(crate) fn recount_boxed<M: MaintainsReviewAggregates>(id: HostKey) -> Boxed<()> {
    Box::pin(recount::<M>(id))
}

/// Recounts every row of `M`, a hundred keys at a time: how many. A trashed row is skipped, as
/// PHP's `query()->chunkById()` under `SoftDeletes`.
pub(crate) async fn recount_all<M: MaintainsReviewAggregates + SoftDeletable>() -> laravel::Result<u64> {
    let mut after: Option<HostKey> = None;
    let mut total = 0_u64;
    loop {
        let query = database::query_without_trashed::<M>();
        let query = match after {
            Some(after) => query.filter(col(key_column::<M>()).gt(after)),
            None => query,
        };
        let ids: Vec<HostKey> = query
            .select_column(col(key_column::<M>()))
            .order_by(col(key_column::<M>()).asc())
            .limit(CHUNK)
            .pluck(key_column::<M>())
            .await?;
        if let Some(after) = after
            && ids.iter().any(|id| *id <= after)
        {
            return Err(stalled::<M>(after));
        }
        for id in &ids {
            recount::<M>(*id).await?;
            total += 1;
        }
        match ids.last() {
            Some(last) if ids.len() as u64 == CHUNK => after = Some(*last),
            _ => return Ok(total),
        }
    }
}

/// The walk read a key at or before its cursor, so the next page would repeat this one forever.
/// ULID keys bind lower case (PHP's `HasUlids`); a table that still mixes in upper-case keys an
/// older build wrote doesn't sort by time under byte order, so the cursor can fall behind.
fn stalled<M: Model>(after: HostKey) -> laravel::Error {
    laravel::Error::msg(format!(
        "Recounting [{}] stopped: the keys did not move past [{after}]. ULID keys must be stored lower case.",
        M::META.table
    ))
}

pub(crate) fn recount_all_boxed<M: MaintainsReviewAggregates + SoftDeletable>() -> Boxed<u64> {
    Box::pin(recount_all::<M>())
}
