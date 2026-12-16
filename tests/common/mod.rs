//! Host fixtures with the PHP contract scenario's morph names: `Member` and `Voter` (both on
//! `entities`), and `Catalog`, which keeps cached aggregates; and the test application (the media
//! library with reviews registered, and the reviews provider).

#![allow(dead_code, missing_docs)]

use std::io::Cursor;
use std::sync::{LazyLock, Mutex};

use laravel::foundation::ApplicationBuilder;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use media_library_for_rust_laravel::MediaLibraryServiceProvider;
use package_toolkit_for_rust_laravel::database::SoftDeletable;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use reviews_for_rust_laravel::events::{
    ReviewApproved, ReviewCreated, ReviewDeleted, ReviewRejected, ReviewResponded, ReviewUpdated, ReviewVerified,
    ReviewVoteRemoved, ReviewVoted,
};
use reviews_for_rust_laravel::{
    CanReview, CanVoteOnReviews, HasReviews, MaintainsReviewAggregates, Review, ReviewsServiceProvider,
};
use serde_json::{Value, json};

laravel::db::migrations!(pub fn fixture_migrations = "tests/migrations");

pub const DIR: &str = env!("CARGO_MANIFEST_DIR");

#[model(table = "entities", morph = "Member")]
pub struct Member {
    pub id: i64,
}

impl CanReview for Member {}
impl CanVoteOnReviews for Member {}

#[model(table = "entities", morph = "Voter")]
pub struct Voter {
    pub id: i64,
}

impl CanVoteOnReviews for Voter {}

#[model(table = "catalogs", morph = "Catalog")]
pub struct Catalog {
    pub id: i64,
    #[default]
    pub reviews_count: i64,
}

impl Catalog {
    /// The cached average, read as a float: SQLite's numeric affinity stores a whole average as an
    /// integer.
    pub async fn stored_average(&self) -> laravel::Result<Option<f64>> {
        laravel::db::table("catalogs")
            .filter(laravel::db::col("id").eq(self.id))
            .value::<Option<f64>>(laravel::db::raw!("cast(reviews_avg as double precision)"))
            .await
            .map(Option::flatten)
    }
}

impl HasReviews for Catalog {}
impl MaintainsReviewAggregates for Catalog {}

/// Soft-deleted, as a PHP model with `SoftDeletes`; the model doesn't map the column.
impl SoftDeletable for Catalog {
    const DELETED_AT: Option<&'static str> = Some("deleted_at");
}

pub fn on_sqlite() -> bool {
    std::env::var("DB_CONNECTION").map_or(true, |connection| connection == "sqlite")
}

/// The reviews provider with the fixtures registered.
pub fn provider() -> ReviewsServiceProvider {
    ReviewsServiceProvider::new().author::<Member>().aggregates::<Catalog>()
}

/// The test application with `provider` and extra environment.
pub fn configure_with(provider: ReviewsServiceProvider, envs: &[(&str, &str)]) -> ApplicationBuilder {
    testing_for_rust_laravel::app::configure(DIR, MediaLibraryServiceProvider::default().model::<Review>())
        .with_providers(|providers| {
            providers.add(provider);
        })
        .with_envs(environment(envs))
        .with_migrations(fixture_migrations())
        .refresh_database()
}

/// The database (in-memory SQLite unless the CI leg says otherwise), the `sync` queue, and `envs`.
pub fn environment(envs: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut all = vec![
        (
            "DB_CONNECTION".to_owned(),
            std::env::var("DB_CONNECTION").unwrap_or_else(|_| "sqlite".to_owned()),
        ),
        (
            "DATABASE_URL".to_owned(),
            std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite::memory:".to_owned()),
        ),
        ("QUEUE_CONNECTION".to_owned(), "sync".to_owned()),
    ];
    all.extend(envs.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())));
    all
}

pub fn configure() -> ApplicationBuilder {
    configure_with(provider(), &[])
}

pub fn create() -> Application {
    configure().create()
}

/// Settings for one test, as `REVIEWS_*` env pairs.
pub fn create_with(envs: &[(&str, &str)]) -> Application {
    configure_with(provider(), envs).create()
}

pub fn r<M: laravel::model::Model<Key = i64>>(model: &M) -> ModelRef {
    ModelRef::new(M::META.morph, *M::META.key.get(model))
}

pub async fn member() -> laravel::Result<Member> {
    create!(Member {}).await
}

pub async fn voter() -> laravel::Result<Voter> {
    create!(Voter {}).await
}

pub async fn catalog() -> laravel::Result<Catalog> {
    create!(Catalog {}).await
}

/// A `width`×`height` JPEG.
pub fn jpeg(width: u32, height: u32) -> Vec<u8> {
    let image = image::RgbImage::from_fn(width, height, |x, y| {
        image::Rgb([
            u8::try_from(x * 5 % 255).unwrap_or(0),
            u8::try_from(y * 3 % 255).unwrap_or(0),
            60,
        ])
    });
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgb8(image)
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Jpeg)
        .expect("encodes");
    bytes
}

/// JSON as PHP's `JSON_PRETTY_PRINT` writes it (four spaces), with the trailing newline.
pub fn php_json(value: &Value) -> String {
    let mut out = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
    serde::Serialize::serialize(value, &mut serializer).expect("serializes");
    String::from_utf8(out).expect("utf-8") + "\n"
}

/// The events the recording application dispatched, in order (one recording test per binary).
pub static EVENTS: LazyLock<Mutex<Vec<Value>>> = LazyLock::new(Mutex::default);

fn push(value: Value) {
    if let Ok(mut events) = EVENTS.lock() {
        events.push(value);
    }
}

/// Records every package event into [`EVENTS`], as the PHP contract scenario's listeners do.
pub fn recording(builder: ApplicationBuilder) -> ApplicationBuilder {
    macro_rules! record {
        ($events:ident, $event:ty, |$e:ident| $value:expr) => {{
            $events.listen(async |$e: laravel::event::Event<$event>| {
                push($value);
                Ok::<(), laravel::Error>(())
            });
        }};
    }
    builder.with_events(|events, _config| {
        record!(
            events,
            ReviewCreated,
            |e| json!({"event": "ReviewCreated", "review": e.review.id, "status": e.review.status})
        );
        record!(
            events,
            ReviewApproved,
            |e| json!({"event": "ReviewApproved", "review": e.review.id})
        );
        record!(
            events,
            ReviewRejected,
            |e| json!({"event": "ReviewRejected", "review": e.review.id, "reason": e.reason})
        );
        record!(
            events,
            ReviewUpdated,
            |e| json!({"event": "ReviewUpdated", "review": e.review.id, "status": e.review.status})
        );
        record!(
            events,
            ReviewVerified,
            |e| json!({"event": "ReviewVerified", "review": e.review.id, "verified": e.verified})
        );
        record!(
            events,
            ReviewResponded,
            |e| json!({"event": "ReviewResponded", "parent": e.parent.id, "response": e.response.id})
        );
        record!(
            events,
            ReviewVoted,
            |e| json!({"event": "ReviewVoted", "review": e.review.id, "vote": e.vote.id, "helpful": e.vote.helpful})
        );
        record!(
            events,
            ReviewVoteRemoved,
            |e| json!({"event": "ReviewVoteRemoved", "review": e.review.id, "voter": e.voter.id})
        );
        record!(
            events,
            ReviewDeleted,
            |e| json!({"event": "ReviewDeleted", "review": e.review.id})
        );
    })
}
