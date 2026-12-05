//! The `reviews:recount` console command (the PHP `RecountReviewsCommand`).

use laravel::console::{Console, command};

use crate::helper::api;

/// Rebuild cached review aggregate columns for a reviewable model.
#[command("reviews:recount")]
pub async fn recount(
    /// The reviewable model's morph name (registered with `ReviewsServiceProvider::aggregates`).
    model: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    let Some(count) = api().await?.recount_all(&model).await? else {
        console.error(format!(
            "[{model}] is not a reviewable model that keeps review aggregates (ReviewsServiceProvider::aggregates)."
        ));
        return Ok(1);
    };
    console.line(format!("Recounted reviews for {count} [{model}] record(s)."));
    Ok(0)
}
