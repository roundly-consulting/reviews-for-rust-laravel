//! The PHP twin's 0003 switched `reviews.parent_id` to cascade on installs that ran its first
//! `create_reviews_table`. The Rust `0001` creates the cascading key itself, so there is nothing
//! to switch; the file keeps the twins' migration lists in step.

use laravel::db::AnyTransaction;

// The migrator awaits every migration.
#[allow(clippy::unused_async)]
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    let _ = tx;
    Ok(())
}
