//! An author model on its own connection: the one-review-per-author lock must hold for the whole
//! create, so the write runs inside a transaction on the author's connection too (as the PHP twin's
//! `CreateReview` does).
//!
//! PostgreSQL only (SQLite has no row locks to probe), and without `refresh_database`: the test
//! harness runs every connection in a transaction that never commits, which would hold the lock
//! either way. The reviews tables live in a SQLite file; the author's table and the probe are on
//! the PostgreSQL leg's database, so it needs both drivers: `--features sqlite,postgres`.

#![cfg(all(feature = "sqlite", feature = "postgres"))]
#![allow(missing_docs)]

mod common;

use std::sync::Mutex;

use laravel::config::database::ConnectionConfig;
use laravel::model::{Created, create, model};
use laravel::testing::prelude::*;
use media_library_for_rust_laravel::MediaLibraryServiceProvider;
use reviews_for_rust_laravel::{CanReview, Review, about};

use common::{Catalog, r};

/// An author whose model reads and writes through the `users` connection.
#[model(table = "remote_members", morph = "Member", connection = "users")]
pub struct RemoteMember {
    pub id: i64,
}

impl CanReview for RemoteMember {}

/// Whether the probe found the author's row locked while the review was being written.
static LOCKED: Mutex<Option<bool>> = Mutex::new(None);

/// Runs inside the create transaction: tries the author's row from a third connection, without
/// waiting for its lock.
async fn probe(event: laravel::event::Event<Created<Review>>) -> laravel::Result<()> {
    let id = event.model.author_id.unwrap_or_default();
    let probe = laravel::db::connection("probe")?;
    let free = laravel::db::query!(probe, "SELECT id FROM remote_members WHERE id = {id} FOR UPDATE NOWAIT")
        .scalar::<i64>()
        .await
        .is_ok();
    *LOCKED.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(!free);
    Ok(())
}

fn postgres() -> Option<String> {
    (!common::on_sqlite()).then(|| std::env::var("DATABASE_URL").unwrap_or_default())
}

fn create() -> Application {
    let url = postgres().unwrap_or_else(|| "sqlite::memory:".to_owned());
    let file = std::env::temp_dir().join(format!("reviews-author-connection-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let sqlite = format!("sqlite://{}?mode=rwc", file.display());
    testing_for_rust_laravel::app::configure(common::DIR, MediaLibraryServiceProvider::default().model::<Review>())
        .with_providers(|providers| {
            providers.add(common::provider().author::<RemoteMember>());
        })
        .with_envs([
            ("DB_CONNECTION".to_owned(), "sqlite".to_owned()),
            ("DATABASE_URL".to_owned(), sqlite),
            ("QUEUE_CONNECTION".to_owned(), "sync".to_owned()),
            ("REVIEWS_ONE_PER_AUTHOR".to_owned(), "true".to_owned()),
        ])
        .with_migrations(common::fixture_migrations())
        .with_config(move |config, _| {
            config
                .database
                .add_connection("users", ConnectionConfig::new(url.clone()));
            config.database.add_connection("probe", ConnectionConfig::new(url));
        })
        .with_events(|events, _| {
            events.listen_at_dispatch(probe);
        })
        .create()
}

#[laravel::test(app = create)]
async fn the_author_lock_on_another_connection_holds_for_the_whole_create(app: Application) -> laravel::Result<()> {
    if postgres().is_none() {
        return Ok(());
    }
    app.command("migrate --force").await.assert_successful();
    let users = laravel::db::connection("users")?;
    laravel::db::query!(users, "DROP TABLE IF EXISTS remote_members")
        .statement()
        .await?;
    laravel::db::query!(users, "CREATE TABLE remote_members (id bigserial PRIMARY KEY)")
        .statement()
        .await?;
    let catalog: Catalog = common::catalog().await?;
    let member = create!(RemoteMember {}).await?;
    let created = about(r(&catalog)).by(r(&member)).rating(4).create().await;
    laravel::db::query!(users, "DROP TABLE remote_members")
        .statement()
        .await?;
    created?;
    assert_eq!(
        *LOCKED.lock().unwrap_or_else(std::sync::PoisonError::into_inner),
        Some(true),
        "the author's row lock was released before the review was written"
    );
    Ok(())
}
