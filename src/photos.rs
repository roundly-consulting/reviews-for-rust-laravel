//! Review photos, stored by the media library under the review (the PHP `HasReviewPhotos`).
//!
//! Register reviews with the media library's provider so it knows the photos bucket:
//! `MediaLibraryServiceProvider::default().model::<Review>()`. The bucket is built from the
//! `REVIEWS_PHOTOS_*` settings once the configuration is final.

use std::collections::BTreeMap;

use laravel::config::Config;
use laravel::time::Moment;
use media_library_for_rust_laravel::data::Visibility;
use media_library_for_rust_laravel::support::responsive::generated_widths;
use media_library_for_rust_laravel::{HasMedia, Media, MediaBucket, MediaBuckets, ModelRegistry, TemporaryUrlOptions};

use crate::config::{PhotoVisibility, ReviewsConfig};
use crate::error::ReviewsError;
use crate::models::Review;

/// The responsive variant name of `width`, as the media library stores it.
fn responsive_name(width: u32) -> String {
    format!("responsive-{width}")
}

impl HasMedia for Review {
    fn register_media_buckets_with(buckets: &mut MediaBuckets, config: &Config) {
        let settings = config.get::<ReviewsConfig>().cloned().unwrap_or_default();
        if !settings.photos_enabled {
            return;
        }
        // The settings were checked when the application booted; a bad value reads its default.
        let visibility = settings.photo_visibility().unwrap_or(PhotoVisibility::Public);
        let mut bucket = MediaBucket::new(settings.photo_bucket()).with_visibility(match visibility {
            PhotoVisibility::Public => Visibility::Public,
            PhotoVisibility::Private => Visibility::Private,
        });
        let accepted = settings.accepted_mime_types().unwrap_or_default();
        if !accepted.is_empty() {
            bucket = bucket.accepts_mime_types(accepted);
        }
        let max_file_size = settings.photo_max_file_size().unwrap_or(0);
        if max_file_size > 0 {
            bucket = bucket.max_file_size(max_file_size);
        }
        if let Some(disk) = settings.photo_disk() {
            bucket = bucket.use_disk(disk);
        } else if visibility == PhotoVisibility::Private {
            // A private photo must not land on the media library's default disk, the web-served
            // `public` one, where it is reachable without a signed URL. Its variants follow it.
            let disk = settings.private_photo_disk();
            bucket = bucket.use_disk(disk.clone()).storing_variants_on_disk(disk);
        }
        // `None` leaves the media library's own ladder; an explicit list overrides it.
        bucket = bucket.responsive_widths(settings.responsive_widths().ok().flatten());
        buckets.add(bucket);
    }
}

impl Review {
    /// The photos bucket's name.
    #[must_use]
    pub fn photos_bucket() -> String {
        ReviewsConfig::current().photo_bucket()
    }

    /// Its photos, in order (none with photos off).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn photos(&self) -> Result<Vec<Media>, ReviewsError> {
        let config = ReviewsConfig::current();
        if !config.photos_enabled {
            return Ok(Vec::new());
        }
        Ok(self.media().get(&config.photo_bucket()).await?)
    }

    /// Whether it has a photo.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn has_photos(&self) -> Result<bool, ReviewsError> {
        Ok(!self.photos().await?.is_empty())
    }

    /// How many photos it has.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn photo_count(&self) -> Result<usize, ReviewsError> {
        Ok(self.photos().await?.len())
    }

    /// The URL of its first photo (`variant` `""`: the original), or the bucket's fallback, or
    /// `""`.
    ///
    /// # Errors
    ///
    /// A database or media error.
    pub async fn first_photo_url(&self, variant: &str) -> Result<String, ReviewsError> {
        let config = ReviewsConfig::current();
        if !config.photos_enabled {
            return Ok(String::new());
        }
        match self.photos().await?.first() {
            Some(media) => self.photo_url(media, variant).await,
            None => Ok(self.media().url(&config.photo_bucket(), variant).await?),
        }
    }

    /// The URLs of its photos.
    ///
    /// # Errors
    ///
    /// A database or media error.
    pub async fn photo_urls(&self, variant: &str) -> Result<Vec<String>, ReviewsError> {
        let mut urls = Vec::new();
        for media in self.photos().await? {
            urls.push(self.photo_url(&media, variant).await?);
        }
        Ok(urls)
    }

    /// A photo's URL: a temporary signed one for a private photo, never its plain URL. A
    /// declared variant that isn't generated yet (a queued responsive width) falls back to the
    /// original rather than a broken link.
    ///
    /// # Errors
    ///
    /// A media error.
    pub async fn photo_url(&self, media: &Media, variant: &str) -> Result<String, ReviewsError> {
        let variant = servable_variant(media, variant).await;
        let library = media_library_for_rust_laravel::media_library().await?;
        if media.is_private() {
            return Ok(library
                .temporary_url(media, &variant, None, TemporaryUrlOptions::default())
                .await?);
        }
        Ok(library.url(media, &variant).await?)
    }

    /// A photo's `srcset`; signed entries for a private photo.
    ///
    /// # Errors
    ///
    /// A media error.
    pub async fn photo_srcset(&self, media: &Media) -> Result<String, ReviewsError> {
        if !media.is_private() {
            return Ok(media_library_for_rust_laravel::media_library()
                .await?
                .srcset(media)
                .await?);
        }
        let mut entries = Vec::new();
        for width in generated_widths(media) {
            entries.push(format!(
                "{} {width}w",
                self.photo_url(media, &responsive_name(width)).await?
            ));
        }
        Ok(entries.join(", "))
    }

    /// An `<img>` tag per photo (`sizes`, `alt` and `class` come from `attributes`); signed URLs
    /// for private photos.
    ///
    /// # Errors
    ///
    /// A media error.
    pub async fn responsive_photos(&self, attributes: &BTreeMap<String, String>) -> Result<Vec<String>, ReviewsError> {
        let mut markup = Vec::new();
        for media in self.photos().await? {
            markup.push(if media.is_private() {
                self.private_responsive_photo(&media, attributes).await?
            } else {
                media_library_for_rust_laravel::media_library()
                    .await?
                    .responsive_image(&media, "", attributes)
                    .await?
            });
        }
        Ok(markup)
    }

    /// A temporary URL of its first photo, valid until `expiry` (`None`: the media library's
    /// default lifetime); `""` without a photo.
    ///
    /// # Errors
    ///
    /// A media error.
    pub async fn first_photo_temporary_url(
        &self,
        variant: &str,
        expiry: Option<Moment>,
    ) -> Result<String, ReviewsError> {
        let Some(media) = self.photos().await?.into_iter().next() else {
            return Ok(String::new());
        };
        let variant = servable_variant(&media, variant).await;
        Ok(media_library_for_rust_laravel::media_library()
            .await?
            .temporary_url(&media, &variant, expiry, TemporaryUrlOptions::default())
            .await?)
    }

    async fn private_responsive_photo(
        &self,
        media: &Media,
        attributes: &BTreeMap<String, String>,
    ) -> Result<String, ReviewsError> {
        let widths = generated_widths(media);
        let base = widths.first().map_or_default(|width| responsive_name(*width));
        let mut pairs: Vec<(&str, String)> = vec![("src", self.photo_url(media, &base).await?)];
        let srcset = self.photo_srcset(media).await?;
        if !srcset.is_empty() {
            pairs.push(("srcset", srcset));
        }
        for name in ["sizes", "alt", "class"] {
            if let Some(value) = attributes.get(name) {
                pairs.push((name, value.clone()));
            }
        }
        if let Some(placeholder) = media.placeholder_data_uri() {
            pairs.push((
                "style",
                format!("background-size:cover;background-image:url('{placeholder}')"),
            ));
        }
        let mut rendered = String::new();
        for (name, value) in &pairs {
            rendered.push(' ');
            rendered.push_str(name);
            rendered.push_str("=\"");
            rendered.push_str(&escape(value));
            rendered.push('"');
        }
        Ok(format!("<img{rendered}>"))
    }
}

/// `variant`, or the original (`""`) when it is a declared variant of the photo's bucket that
/// isn't generated yet.
async fn servable_variant(media: &Media, variant: &str) -> String {
    if variant.is_empty() || media.has_generated_variant(variant) {
        return variant.to_owned();
    }
    let declared = declared_variants(media).await;
    if declared.iter().any(|name| name == variant) {
        String::new()
    } else {
        variant.to_owned()
    }
}

/// The variant names declared for the photo's bucket on reviews: the bucket's own, its responsive
/// widths and the model-level ones.
pub(crate) async fn declared_variants(media: &Media) -> Vec<String> {
    let Ok(registry) = package_toolkit_for_rust_laravel::app::resolve::<ModelRegistry>().await else {
        return Vec::new();
    };
    let Some(definition) = registry.get(<Review as laravel::model::Model>::META.morph) else {
        return Vec::new();
    };
    let bucket = definition.buckets.get(&media.bucket_name);
    let mut names: Vec<String> = bucket.map_or_default(|bucket| {
        bucket
            .variants()
            .all()
            .iter()
            .map(|variant| variant.name.clone())
            .collect()
    });
    names.extend(
        bucket
            .and_then(MediaBucket::responsive_widths_list)
            .unwrap_or_default()
            .into_iter()
            .map(responsive_name),
    );
    names.extend(
        definition
            .variants
            .for_bucket(&media.bucket_name)
            .into_iter()
            .map(|variant| variant.name),
    );
    names
}

/// The variants a photo gets once generated: the declared ones, without responsive widths wider
/// than the original (the media library skips those).
pub(crate) async fn variants_to_warm(media: &Media) -> Vec<String> {
    let original = media.width.filter(|width| *width > 0);
    declared_variants(media)
        .await
        .into_iter()
        .filter(|name| {
            name.strip_prefix("responsive-")
                .and_then(|width| width.parse::<i64>().ok())
                .is_none_or(|width| original.is_none_or(|original| width <= original))
        })
        .collect()
}

/// HTML attribute escaping (Laravel's `e()`).
fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('\'', "&#039;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
