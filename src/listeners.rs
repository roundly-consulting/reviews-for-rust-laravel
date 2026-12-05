//! The package's listeners, registered by the provider as the PHP twin's are: aggregate syncing
//! with `REVIEWS_CACHE_AGGREGATES` on, photo warming with photos on.

use laravel::event::Event;
use laravel::model::{Created, Deleted, Updated};
use media_library_for_rust_laravel::MediaConfig;
use media_library_for_rust_laravel::jobs::GenerateVariantsJob;

use crate::config::ReviewsConfig;
use crate::error::framework;
use crate::events::ReviewApproved;
use crate::models::Review;
use crate::photos::variants_to_warm;
use crate::support::hosts::registry;

/// Recounts a review's subject when its model keeps aggregates (the PHP
/// `ReviewAggregateObserver`). Owner responses never move a rating, so they are skipped. Runs
/// inside the write's transaction: the recount commits or rolls back with it.
async fn sync(review: &Review) -> laravel::Result<()> {
    if review.is_response() {
        return Ok(());
    }
    let Some(subject) = review.reviewable() else {
        return Ok(());
    };
    let hosts = registry().await;
    if !hosts.maintains(&subject.kind) {
        return Ok(());
    }
    hosts.recount(&subject).await.map(|_| ()).map_err(framework)
}

pub(crate) async fn sync_created(event: Event<Created<Review>>) -> laravel::Result<()> {
    sync(&event.model).await
}

pub(crate) async fn sync_updated(event: Event<Updated<Review>>) -> laravel::Result<()> {
    sync(&event.model).await
}

pub(crate) async fn sync_deleted(event: Event<Deleted<Review>>) -> laravel::Result<()> {
    sync(&event.model).await
}

/// Queues the variants of an approved review's photos (the PHP `WarmReviewPhotoVariants`), so
/// the first visitor doesn't wait for them. The job carries only the media key and the variant
/// names.
pub(crate) async fn warm_photo_variants(event: Event<ReviewApproved>) -> laravel::Result<()> {
    let config = ReviewsConfig::current();
    if !config.photos_enabled || !config.photos_warm_on_approval {
        return Ok(());
    }
    let media_config = laravel::config().get::<MediaConfig>().cloned();
    for media in event.review.photos().await.map_err(framework)? {
        let variant_names = variants_to_warm(&media).await;
        if variant_names.is_empty() {
            continue;
        }
        let mut dispatch = GenerateVariantsJob {
            media_id: media.id,
            variant_names,
        }
        .dispatch();
        // On the media library's queue, as its own variant jobs are.
        if let Some(connection) = media_config
            .as_ref()
            .and_then(|config| config.queue_connection.as_ref())
        {
            dispatch = dispatch.on_connection(connection);
        }
        if let Some(queue) = media_config.as_ref().and_then(|config| config.queue_name.as_ref()) {
            dispatch = dispatch.on_queue(queue);
        }
        dispatch.await?;
    }
    Ok(())
}
