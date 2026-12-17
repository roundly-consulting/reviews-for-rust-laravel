<!-- roundly-hero:start -->
<p align="center">
  <a href="https://roundly-consulting.com/open-source/docs/reviews-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=reviews-for-rust-laravel">
    <img src="https://raw.githubusercontent.com/roundly-consulting/reviews-for-rust-laravel/main/art/hero.png" alt="Reviews for Rust Laravel — Roundly open source" width="100%">
  </a>
</p>
<!-- roundly-hero:end -->

<!-- roundly-badges:start -->
<p align="center">
  <a href="https://crates.io/crates/reviews-for-rust-laravel"><img src="https://img.shields.io/crates/v/reviews-for-rust-laravel?style=flat-square&label=release" alt="Latest release"></a>
  <a href="https://docs.rs/reviews-for-rust-laravel"><img src="https://img.shields.io/docsrs/reviews-for-rust-laravel?style=flat-square&label=docs.rs" alt="docs.rs"></a>
  <a href="https://github.com/roundly-consulting/reviews-for-rust-laravel/actions/workflows/run-tests.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/reviews-for-rust-laravel/run-tests.yml?branch=main&style=flat-square&label=tests" alt="Tests"></a>
  <a href="https://github.com/roundly-consulting/reviews-for-rust-laravel/actions/workflows/lint.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/reviews-for-rust-laravel/lint.yml?branch=main&style=flat-square&label=lint" alt="Lint"></a>
  <a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/donate-support%20our%20open%20source-F24E29?style=flat-square&logo=stripe&logoColor=white" alt="Donate"></a>
  <a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/patreon-become%20a%20patron-F96854?style=flat-square&logo=patreon&logoColor=white" alt="Patreon"></a>
  <a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=reviews-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=flat-square&logo=bitcoin&logoColor=white" alt="Crypto"></a>
</p>
<!-- roundly-badges:end -->

# Reviews for Rust Laravel

Ratings and reviews for any Laravel Rust model: moderation, owner responses, helpful votes,
cached rating aggregates and review photos. The Rust twin of
[reviews-for-laravel](https://github.com/roundly-consulting/reviews-for-laravel): same tables,
same rounding, same JSON.

## Installation

Requires Rust 1.99 and Laravel Rust 0.4.

```bash
cargo add reviews-for-rust-laravel
cargo add media-library-for-rust-laravel
```

Your app adds the media library's provider before the reviews one. The crate's `sqlite`,
`postgres` and `mysql` features are for its standalone builds, tests and docs.rs only: your app's
own `laravel-rust` driver feature (`database-postgres`, `database-mysql` or `database-sqlite`)
completes the build. Hosts keyed by UUID or ULID (`REVIEWS_KEY_TYPE`) enable the matching feature:

```toml
reviews-for-rust-laravel = { version = "0.2", features = ["uuid-keys"] } # or "ulid-keys"
```

## Usage

Mark your models, register the providers (reviews store their photos in the media library), then
write and read reviews:

```rust
use media_library_for_rust_laravel::MediaLibraryServiceProvider;
use reviews_for_rust_laravel::{CanReview, HasReviews, ModelRef, Review, ReviewsServiceProvider, reviews};

impl HasReviews for Product {}
impl CanReview for User {}

Application::configure().with_providers(|providers| {
    providers.add(MediaLibraryServiceProvider::default().model::<Review>());
    providers.add(ReviewsServiceProvider::new().author::<User>());
});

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
```

<!-- roundly-docs:start -->
## Documentation

The full documentation (configuration, every feature and its API, and testing) lives on our
website: **[roundly-consulting.com/open-source/docs/reviews-for-rust-laravel](https://roundly-consulting.com/open-source/docs/reviews-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=reviews-for-rust-laravel)**

Release notes are in [CHANGELOG.md](CHANGELOG.md). To contribute, see the
[contributing guide](https://github.com/roundly-consulting/.github/blob/main/CONTRIBUTING.md).
<!-- roundly-docs:end -->

<!-- roundly-support:start -->
## Support our work

This crate is free and open source, built and maintained by
[Roundly Consulting](https://roundly-consulting.com/open-source?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=reviews-for-rust-laravel).
If it saves you time, please consider supporting our open-source work — a one-time donation, a
monthly pledge on Patreon or a crypto donation helps fund maintenance, new features and new
packages.

<a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/Donate-Support%20Roundly%20open%20source-F24E29?style=for-the-badge&logo=stripe&logoColor=white" alt="Donate to Roundly open source"></a>
<a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/Patreon-Become%20a%20patron-F96854?style=for-the-badge&logo=patreon&logoColor=white" alt="Become a patron on Patreon"></a>
<a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=reviews-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/Crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=for-the-badge&logo=bitcoin&logoColor=white" alt="Donate crypto: BTC, ETH, BNB or SOL"></a>
<!-- roundly-support:end -->

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md).
