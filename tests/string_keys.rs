//! Reviewables, authors and voters keyed by UUID or ULID (`REVIEWS_KEY_TYPE=uuid|ulid`), built
//! with the `uuid-keys` / `ulid-keys` feature:
//! `cargo test --features sqlite,uuid-keys --test string_keys`. The PHP twin's string-keyed
//! `reviews.key_type` (`morphKey('reviewable' | 'author' | 'voter', …)`).

#![cfg(any(feature = "uuid-keys", feature = "ulid-keys"))]
#![allow(missing_docs)]

use laravel::foundation::ApplicationBuilder;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use media_library_for_rust_laravel::MediaLibraryServiceProvider;
use reviews_for_rust_laravel::{
    CanReview, CanVoteOnReviews, HasReviews, HostKey, MaintainsReviewAggregates, ModelRef, Review, ReviewResource,
    ReviewVote, ReviewsError, ReviewsServiceProvider, SoftDeletable, about, host_key_type, reviews,
};

laravel::db::migrations!(fn string_migrations = "tests/string_migrations");

#[model(table = "entities", morph = "Member")]
pub struct Member {
    pub id: HostKey,
}

impl CanReview for Member {}
impl CanVoteOnReviews for Member {}

#[model(table = "catalogs", morph = "Catalog")]
pub struct Catalog {
    pub id: HostKey,
    #[default]
    pub reviews_count: i64,
}

impl HasReviews for Catalog {}
impl MaintainsReviewAggregates for Catalog {}
impl SoftDeletable for Catalog {}

fn new_key() -> HostKey {
    #[cfg(feature = "uuid-keys")]
    {
        laravel::str::uuid7()
    }
    #[cfg(feature = "ulid-keys")]
    {
        laravel::str::ulid()
    }
}

fn configure(key_type: &str) -> ApplicationBuilder {
    let connection = std::env::var("DB_CONNECTION").unwrap_or_else(|_| "sqlite".to_owned());
    let url = std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite::memory:".to_owned());
    testing_for_rust_laravel::app::configure(
        env!("CARGO_MANIFEST_DIR"),
        MediaLibraryServiceProvider::default().model::<Review>(),
    )
    .with_providers(|providers| {
        providers.add(ReviewsServiceProvider::new().author::<Member>().aggregates::<Catalog>());
    })
    .with_envs([
        ("DB_CONNECTION".to_owned(), connection),
        ("DATABASE_URL".to_owned(), url),
        ("QUEUE_CONNECTION".to_owned(), "sync".to_owned()),
        ("REVIEWS_KEY_TYPE".to_owned(), key_type.to_owned()),
        ("REVIEWS_ONE_PER_AUTHOR".to_owned(), "true".to_owned()),
    ])
    .with_migrations(string_migrations())
    .refresh_database()
}

fn keyed() -> Application {
    configure(host_key_type()).create()
}

async fn member() -> laravel::Result<Member> {
    create!(Member { id: new_key() }).await
}

async fn catalog() -> laravel::Result<Catalog> {
    create!(Catalog { id: new_key() }).await
}

#[derive(Debug, laravel::db::FromRow)]
struct Aggregates {
    reviews_count: i64,
}

#[laravel::test(app = keyed)]
async fn string_keyed_hosts_review_respond_vote_and_recount(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (shop, ada, owner, grace) = (catalog().await?, member().await?, member().await?, member().await?);
    let review = shop
        .add_review(ModelRef::of(&ada))
        .rating(4)
        .content("Solid")
        .approved()
        .create()
        .await?;
    assert_eq!(review.reviewable_id, Some(shop.id));
    assert_eq!(review.author_id, Some(ada.id));
    assert_eq!(review.reviewable(), Some(ModelRef::of(&shop)));
    assert_eq!(review.author(), Some(ModelRef::of(&ada)));
    assert!(ada.has_reviewed(&ModelRef::of(&shop)).await?);
    assert_eq!(ada.reviews_authored().count().await?, 1);
    assert_eq!(shop.reviews().count().await?, 1);

    // One review per author, locked on the string-keyed author row.
    let again = shop.add_review(ModelRef::of(&ada)).rating(2).create().await;
    assert!(again.is_err(), "{again:?}");

    let response = review.respond(&ModelRef::of(&owner), "Thanks", None).await?;
    assert_eq!(response.reviewable_id, Some(shop.id));
    assert_eq!(response.author_id, Some(owner.id));

    let vote = grace.vote_on(&review, true).await?;
    assert_eq!(vote.voter_id, Some(grace.id));
    assert_eq!(vote.voter(), Some(ModelRef::of(&grace)));
    assert!(grace.has_voted_on(&review).await?);
    assert!(grace.voted_helpful_on(&review).await?);
    assert!(!ada.has_voted_on(&review).await?);
    let flipped = reviews().await?.vote(&review, &ModelRef::of(&grace), false).await?;
    assert_eq!(flipped.id, vote.id);
    assert!(grace.remove_vote_from(&review).await?);
    assert!(!grace.has_voted_on(&review).await?);

    // Cached aggregates, by key and for every string-keyed row.
    let summary = about(ModelRef::of(&shop)).summary().await?;
    assert_eq!((summary.average, summary.count), (Some(4.0), 1));
    assert!(shop.recount_reviews().await?);
    let stored: Vec<Aggregates> = laravel::db::table("catalogs")
        .filter(laravel::db::col("id").eq(shop.id))
        .select(["reviews_count"])
        .get()
        .await?;
    assert_eq!(stored.first().map(|row| row.reviews_count), Some(1));
    catalog().await?;
    assert_eq!(reviews().await?.recount_all("Catalog").await?, Some(2));

    // The resource renders the string keys.
    let rendered = serde_json::to_value(ReviewResource::new(&review).await?)?;
    assert_eq!(rendered["author"]["id"], serde_json::json!(ada.id.to_string()));
    assert_eq!(rendered["reviewable"]["id"], serde_json::json!(shop.id.to_string()));
    Ok(())
}

#[laravel::test(app = keyed)]
async fn keys_this_build_does_not_store_are_refused(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (shop, ada) = (catalog().await?, member().await?);
    let review = shop
        .add_review(ModelRef::of(&ada))
        .rating(5)
        .approved()
        .create()
        .await?;
    let canonical = ada.id.to_string();
    let mut others = vec![
        ModelRef::new("Member", 5_i64),
        ModelRef::new("Member", "5"),
        ModelRef::new("Member", format!(" {canonical}")),
        ModelRef::new("Member", format!("{{{canonical}}}")),
    ];
    if host_key_type() == "uuid" {
        others.push(ModelRef::new("Member", canonical.to_uppercase()));
        others.push(ModelRef::new("Member", canonical.replace('-', "")));
    } else {
        // Mixed case: lower case but for the first letter.
        let mut mixed = canonical.to_lowercase();
        if let Some(at) = mixed.find(|c: char| c.is_ascii_alphabetic()) {
            mixed.replace_range(at..=at, &mixed[at..=at].to_uppercase());
        }
        others.push(ModelRef::new("Member", mixed));
    }
    let described = if host_key_type() == "uuid" { "UUID" } else { "ULID" };
    for other in others {
        let created = shop.add_review(other.clone()).rating(3).create().await;
        assert!(
            matches!(created, Err(ReviewsError::UnsupportedKey(_))),
            "{other:?}: {created:?}"
        );
        let message = created.err().map_or_default(|error| error.to_string());
        assert!(message.contains(&format!("Only {described} model keys")), "{message}");
        let voted = reviews().await?.vote(&review, &other, true).await;
        assert!(matches!(voted, Err(ReviewsError::UnsupportedKey(_))), "{voted:?}");
        assert_eq!(Review::query().filter(Review::authored_by(&other)).count().await?, 0);
        let catalog_ref = ModelRef::new("Catalog", other.id.clone());
        assert!(matches!(
            about(catalog_ref).count().await,
            Err(ReviewsError::UnsupportedKey(_))
        ));
        let factory = std::panic::catch_unwind(|| Review::factory().by_author(&other));
        assert!(factory.is_err(), "{other:?}");
    }

    // A ULID reads in PHP's lower case too, and names the same row.
    if host_key_type() == "ulid" {
        let lower = ModelRef::new("Member", canonical.to_lowercase());
        assert_eq!(Review::query().filter(Review::authored_by(&lower)).count().await?, 1);
        let vote = reviews().await?.vote(&review, &lower, true).await?;
        assert_eq!(vote.voter_id, Some(ada.id));
    }

    // The factories take the build's keys.
    let made = Review::factory()
        .for_reviewable(&ModelRef::of(&shop))
        .by_author(&ModelRef::of(&ada))
        .create()
        .await?;
    assert_eq!((made.reviewable_id, made.author_id), (Some(shop.id), Some(ada.id)));
    let vote = ReviewVote::factory()
        .for_review(made.id)
        .by_voter(&ModelRef::of(&ada))
        .create()
        .await?;
    assert_eq!(vote.voter_id, Some(ada.id));
    Ok(())
}

#[laravel::test]
async fn a_key_type_other_than_the_build_stores_stops_the_boot() {
    for key_type in ["bigint", "", if host_key_type() == "uuid" { "ulid" } else { "uuid" }] {
        let error = configure(key_type)
            .create()
            .boot()
            .await
            .err()
            .map_or_default(|error| error.to_string());
        assert!(error.contains("reviews.key_type"), "{key_type}: {error}");
        assert!(error.contains(&format!("expected {}", host_key_type())), "{error}");
    }
    let unknown = configure("string")
        .create()
        .boot()
        .await
        .err()
        .map_or_default(|error| error.to_string());
    assert!(unknown.contains("bigint, uuid, ulid"), "{unknown}");
    let upper = configure(&format!(" {} ", host_key_type().to_uppercase()))
        .create()
        .boot()
        .await;
    assert!(upper.is_ok(), "the build's key type in any case boots");
}

/// Q28: ULID keys bind lower case, as PHP's `HasUlids` stores them, so a keyset walk over a table
/// PHP wrote moves past every page and recounts every row.
#[cfg(feature = "ulid-keys")]
#[laravel::test(app = keyed)]
async fn recounting_lower_case_ulids_walks_every_row(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let rows: Vec<_> = (0..101)
        .map(|_| laravel::db::values! { id: laravel::str::ulid().to_string().to_ascii_lowercase() })
        .collect();
    laravel::db::table("catalogs").insert(rows).await?;
    let walked = tokio::time::timeout(std::time::Duration::from_secs(30), async {
        reviews().await?.recount_all("Catalog").await
    })
    .await;
    let Ok(walked) = walked else {
        panic!("it repeated a page forever");
    };
    assert_eq!(walked?, Some(101));
    Ok(())
}

/// Q28: ULID reviewable, author and voter keys are stored lower case, as PHP's `HasUlids` writes
/// them, so rows PHP wrote are found however the caller spells the key.
#[cfg(feature = "ulid-keys")]
#[laravel::test(app = keyed)]
async fn ulid_host_keys_are_stored_and_matched_lower_case(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = member().await?;
    let shop = catalog().await?;
    let review = shop
        .add_review(ModelRef::of(&ada))
        .rating(5)
        .approved()
        .create()
        .await?;
    reviews().await?.vote(&review, &ModelRef::of(&ada), true).await?;
    let lower = |column: &'static str, table: &'static str| async move {
        laravel::db::table(table).select([column]).pluck::<String>(column).await
    };
    assert_eq!(
        lower("author_id", "reviews").await?,
        vec![ada.id.to_string().to_lowercase()]
    );
    assert_eq!(
        lower("reviewable_id", "reviews").await?,
        vec![shop.id.to_string().to_lowercase()]
    );
    assert_eq!(
        lower("voter_id", "review_votes").await?,
        vec![ada.id.to_string().to_lowercase()]
    );
    let upper = ModelRef::new("Member", ada.id.to_string().to_uppercase());
    assert_eq!(Review::query().filter(Review::authored_by(&upper)).count().await?, 1);
    Ok(())
}
