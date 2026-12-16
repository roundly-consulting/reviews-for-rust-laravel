//! A subject's rating reads: approved, live, top-level reviews only (the PHP `ReviewableScope`).

use std::collections::BTreeMap;

use laravel::db::AssertSqlSafe;
use laravel::db::{self, Builder, Driver, col};
use media_library_for_rust_laravel::Media;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::config::ReviewsConfig;
use crate::data::{Distribution, RatingSummary};
use crate::error::ReviewsError;
use crate::models::Review;
use crate::support::hosts::key;

/// The subject's reviews, owner responses excluded (deleted ones excluded too).
pub(crate) fn reviews_of(reviewable: &ModelRef) -> Result<Builder<Review>, ReviewsError> {
    let id = key(reviewable)?;
    Ok(Review::query().filter(
        Review::top_level()
            & Review::kept()
            & Review::reviewable_type.eq(Some(reviewable.kind.clone()))
            & Review::reviewable_id.eq(Some(id)),
    ))
}

fn approved(reviewable: &ModelRef) -> Result<Builder<Review>, ReviewsError> {
    Ok(reviews_of(reviewable)?.filter(Review::approved()))
}

pub(crate) async fn average(reviewable: &ModelRef) -> Result<Option<f64>, ReviewsError> {
    Ok(approved(reviewable)?.avg("rating").await?)
}

pub(crate) async fn count(reviewable: &ModelRef) -> Result<u64, ReviewsError> {
    Ok(approved(reviewable)?.count().await?)
}

pub(crate) async fn distribution(reviewable: &ModelRef) -> Result<Distribution, ReviewsError> {
    let rows: Vec<(i64, i64)> = approved(reviewable)?
        .filter(Review::rated())
        .select_column("rating")
        .select(("rating", col("*").count().alias("aggregate")))
        .group_by(["rating"])
        .order_by("rating")
        .get()
        .await?;
    Ok(Distribution(
        rows.into_iter()
            .map(|(rating, count)| (rating, u64::try_from(count).unwrap_or(0)))
            .collect::<BTreeMap<_, _>>(),
    ))
}

/// The approved reviews' photos (`None` with photos off): media in the photos bucket owned by
/// one of them. The media key column is text, so the review key is cast to compare. On MySQL the
/// cast takes the connection's collation, which needn't be the table's (Laravel Rust 0.3 connects as
/// `utf8mb4_general_ci`, a MySQL 8 table defaults to `utf8mb4_0900_ai_ci`): an explicit binary
/// collation keeps the comparison legal, and a key of digits compares the same under any of them.
fn photos(reviewable: &ModelRef) -> Result<Option<Builder<Media>>, ReviewsError> {
    let config = ReviewsConfig::current();
    if !config.photos_enabled {
        return Ok(None);
    }
    let cast = match db::default_connection()?.driver() {
        Driver::MySql | Driver::MariaDb => "cast(reviews.id as char) collate utf8mb4_bin",
        _ => "cast(reviews.id as varchar)",
    };
    let keys = approved(reviewable)?
        .select_column("id")
        .select([db::raw!(AssertSqlSafe(cast))]);
    Ok(Some(Media::not_trashed().filter(
        Media::bucket_name.eq(config.photo_bucket())
            & Media::model_type.eq(Some(<Review as laravel::model::Model>::META.morph.to_owned()))
            & Media::model_id.is_in(keys),
    )))
}

pub(crate) async fn photo_count(reviewable: &ModelRef) -> Result<u64, ReviewsError> {
    match photos(reviewable)? {
        Some(photos) => Ok(photos.count().await?),
        None => Ok(0),
    }
}

pub(crate) async fn reviews_with_photos(reviewable: &ModelRef) -> Result<u64, ReviewsError> {
    match photos(reviewable)? {
        Some(photos) => Ok(photos.select_column("model_id").distinct().count().await?),
        None => Ok(0),
    }
}

pub(crate) async fn summary(reviewable: &ModelRef) -> Result<RatingSummary, ReviewsError> {
    Ok(RatingSummary {
        average: average(reviewable).await?,
        count: count(reviewable).await?,
        distribution: distribution(reviewable).await?,
        photo_count: photo_count(reviewable).await?,
        reviews_with_photos: reviews_with_photos(reviewable).await?,
    })
}
