//! The README's usage example, run as written.

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]
#![allow(missing_docs)]

mod common;

use laravel::model::{create, model};
use laravel::testing::prelude::*;
use media_library_for_rust_laravel::MediaLibraryServiceProvider;
use reviews_for_rust_laravel::{
    CanReview, HasReviews, ModelRef, Review, ReviewsApi, ReviewsManager, ReviewsServiceProvider, reviews,
};

#[model(table = "catalogs")]
pub struct Product {
    pub id: i64,
}

#[model(table = "entities")]
pub struct User {
    pub id: i64,
}

impl HasReviews for Product {}
impl CanReview for User {}

fn create() -> Application {
    testing_for_rust_laravel::app::configure(common::DIR, MediaLibraryServiceProvider::default().model::<Review>())
        .with_providers(|providers| {
            providers.add(ReviewsServiceProvider::new().author::<User>());
        })
        .with_envs(common::environment(&[]))
        .with_migrations(common::fixture_migrations())
        .refresh_database()
        .create()
}

#[laravel::test(app = create)]
async fn the_readme_example_runs(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product = create!(Product {}).await?;
    let (ada, owner, grace) = (
        create!(User {}).await?,
        create!(User {}).await?,
        create!(User {}).await?,
    );

    // Write a review: the moderator settles its status (pending by default).
    let review = product
        .add_review(ModelRef::of(&ada))
        .rating(5)
        .title("Great")
        .content("Fits perfectly")
        .create()
        .await?;

    // Approve it, answer it, vote it helpful.
    let review = reviews().await?.approve(&review).await?;
    review.respond(&ModelRef::of(&owner), "Thank you!", None).await?;
    reviews().await?.vote(&review, &ModelRef::of(&grace), true).await?;

    // Approved, top-level reviews only.
    let summary = product.rating_summary().await?;
    assert_eq!((summary.average, summary.count), (Some(5.0), 1));
    Ok(())
}

#[tokio::test]
async fn outside_an_application_the_api_is_an_error_not_a_panic() {
    assert!(reviews().await.is_err());
    let error = ReviewsManager
        .recount(&ModelRef::new("Product", 1))
        .await
        .err()
        .unwrap_or_else(|| panic!("recounted"));
    assert!(
        error.to_string().contains("needs a running Laravel Rust application"),
        "{error}"
    );
}
