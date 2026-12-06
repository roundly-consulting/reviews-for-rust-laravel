//! The package settings (`REVIEWS_*`).

// One flag per PHP setting: the twin's config keys, not a state machine.
#![allow(clippy::struct_excessive_bools)]

use laravel::config::Section;
use laravel::context::Context;
use package_toolkit_for_rust_laravel::config::{ConfigError, ensure_one_of};

use crate::enums::ReviewStatus;

/// The tinyint `rating` column's ceiling.
const RATING_CEILING: i64 = 255;

/// The package's settings, read from the environment (the PHP twin's `config/reviews.php`).
///
/// Settings the PHP twin keeps in the config file without an env variable read `REVIEWS_<KEY>`
/// here; hosts may also change them in code with `config.section_mut::<ReviewsConfig>()`. A blank
/// value is not set, so the default applies. Every value is checked when the application boots,
/// so a typo stops it instead of quietly picking a side (unlimited photos, public photos).
#[derive(Clone, Debug, Section)]
pub struct ReviewsConfig {
    /// Run the package migrations (`REVIEWS_RUN_MIGRATIONS`); off when the host copies them.
    #[env("REVIEWS_RUN_MIGRATIONS", default = true)]
    pub run_migrations: bool,

    /// The key type of the reviewable, author and voter columns (`REVIEWS_KEY_TYPE`: `bigint`,
    /// `uuid` or `ulid`). It must be the type this build stores
    /// ([`host_key_type`](crate::host_key_type)): `uuid` and `ulid` need the `uuid-keys` /
    /// `ulid-keys` feature.
    #[env("REVIEWS_KEY_TYPE", default = "bigint")]
    pub key_type: String,

    /// The lowest rating (`REVIEWS_MIN_RATING`, 0–255).
    #[env("REVIEWS_MIN_RATING", default = "1")]
    pub min_rating: String,

    /// The highest rating (`REVIEWS_MAX_RATING`, from the minimum (at least 1) to 255).
    #[env("REVIEWS_MAX_RATING", default = "5")]
    pub max_rating: String,

    /// Where an undecided review lands (`REVIEWS_DEFAULT_STATUS`: `pending`, `approved` or
    /// `rejected`).
    #[env("REVIEWS_DEFAULT_STATUS", default = "pending")]
    pub default_status: String,

    /// Approve new and re-moderated reviews without asking the moderator
    /// (`REVIEWS_AUTO_APPROVE`).
    #[env("REVIEWS_AUTO_APPROVE", default = false)]
    pub auto_approve: bool,

    /// Send an edited review whose moderation is undecided back to the default status
    /// (`REVIEWS_RESET_STATUS_ON_EDIT`).
    #[env("REVIEWS_RESET_STATUS_ON_EDIT", default = true)]
    pub reset_status_on_edit: bool,

    /// One (live, top-level) review per author per subject (`REVIEWS_ONE_PER_AUTHOR`).
    #[env("REVIEWS_ONE_PER_AUTHOR", default = false)]
    pub one_per_author: bool,

    /// The bundled moderator (`REVIEWS_MODERATOR`: `null` or `word_list`). A host binds its own
    /// `Arc<dyn ReviewModerator>` in `with_services` instead.
    #[env("REVIEWS_MODERATOR", default = "null")]
    pub moderator: String,

    /// The word list's banned words and phrases (`REVIEWS_BANNED_WORDS`, a comma list).
    #[env("REVIEWS_BANNED_WORDS", separator = ",", default = Vec::new())]
    pub banned_words: Vec<String>,

    /// Keep `reviews_count` / `reviews_avg` on registered aggregate subjects in sync
    /// (`REVIEWS_CACHE_AGGREGATES`).
    #[env("REVIEWS_CACHE_AGGREGATES", default = false)]
    pub cache_aggregates: bool,

    /// The photos switch (`REVIEWS_PHOTOS_ENABLED`).
    #[env("REVIEWS_PHOTOS_ENABLED", default = true)]
    pub photos_enabled: bool,

    /// The media bucket photos go to (`REVIEWS_PHOTOS_BUCKET`).
    #[env("REVIEWS_PHOTOS_BUCKET", default = "photos")]
    pub photos_bucket: String,

    /// The disk every photo goes to (`REVIEWS_PHOTOS_DISK`); not set: by visibility.
    #[env("REVIEWS_PHOTOS_DISK", default = "")]
    pub photos_disk: String,

    /// The disk private photos (and their variants) go to when no disk is set
    /// (`REVIEWS_PHOTOS_PRIVATE_DISK`).
    #[env("REVIEWS_PHOTOS_PRIVATE_DISK", default = "local")]
    pub photos_private_disk: String,

    /// Photos per review (`REVIEWS_PHOTOS_MAX`; 0 = unlimited).
    #[env("REVIEWS_PHOTOS_MAX", default = "5")]
    pub photos_max: String,

    /// The largest photo in bytes (`REVIEWS_PHOTOS_MAX_FILE_SIZE`; 0 = no cap).
    #[env("REVIEWS_PHOTOS_MAX_FILE_SIZE", default = "5242880")]
    pub photos_max_file_size: String,

    /// The accepted mime types (`REVIEWS_PHOTOS_ACCEPTED_MIME_TYPES`, a comma list).
    #[env("REVIEWS_PHOTOS_ACCEPTED_MIME_TYPES", separator = ",", default = ["image/jpeg", "image/png", "image/webp", "image/gif"]
        .map(str::to_owned)
        .to_vec())]
    pub photos_accepted_mime_types: Vec<String>,

    /// The responsive widths (`REVIEWS_PHOTOS_RESPONSIVE_WIDTHS`, a comma list; blank: the
    /// media library's ladder).
    #[env("REVIEWS_PHOTOS_RESPONSIVE_WIDTHS", separator = ",", default = ["320", "640", "1024"]
        .map(str::to_owned)
        .to_vec())]
    pub photos_responsive_widths: Vec<String>,

    /// `public` or `private` (`REVIEWS_PHOTOS_VISIBILITY`).
    #[env("REVIEWS_PHOTOS_VISIBILITY", default = "public")]
    pub photos_visibility: String,

    /// Queue variant generation when a review is approved (`REVIEWS_PHOTOS_WARM_ON_APPROVAL`).
    #[env("REVIEWS_PHOTOS_WARM_ON_APPROVAL", default = true)]
    pub photos_warm_on_approval: bool,
}

/// The photos' visibility.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhotoVisibility {
    /// Plain (CDN-rewritable) URLs.
    Public,
    /// Signed URLs only, on the private disk unless a disk is set.
    Private,
}

fn blank(value: &str) -> bool {
    value.trim().is_empty()
}

/// A whole number in `min..=max`, or `None`.
fn whole(value: &str, min: i64, max: i64) -> Option<i64> {
    let value = value.trim();
    if value.is_empty()
        || !value
            .bytes()
            .enumerate()
            .all(|(at, byte)| byte.is_ascii_digit() || (at == 0 && byte == b'-'))
    {
        return None;
    }
    value.parse::<i64>().ok().filter(|number| (min..=max).contains(number))
}

fn integer(key: &str, value: &str, default: i64, min: i64, max: i64) -> Result<i64, ConfigError> {
    if blank(value) {
        return Ok(default);
    }
    whole(value, min, max)
        .ok_or_else(|| ConfigError::invalid(key, value, format!("expected a whole number from {min} to {max}")))
}

impl ReviewsConfig {
    /// The settings of the running application; the defaults outside one (a unit test, a raw
    /// Tokio task), never a panic.
    #[must_use]
    pub fn current() -> Self {
        Context::current()
            .and_then(|_| laravel::config().get::<Self>().cloned())
            .unwrap_or_default()
    }

    /// Checks every setting, as the PHP twin's strict readers do one by one.
    ///
    /// # Errors
    ///
    /// The first problem: a key type other than the one this build stores, a rating bound outside its range, an
    /// unknown status, moderator or visibility, a junk photo count, size or width, or a blank
    /// mime type or banned word.
    pub fn validate(&self) -> Result<(), ConfigError> {
        let key_type = or(&self.key_type, "bigint").to_ascii_lowercase();
        ensure_one_of("reviews.key_type", &key_type, &["bigint", "uuid", "ulid"])?;
        if key_type != crate::keys::host_key_type() {
            return Err(ConfigError::invalid(
                "reviews.key_type",
                &self.key_type,
                format!(
                    "expected {}, the type this build stores (enable the `uuid-keys` or `ulid-keys` feature for another)",
                    crate::keys::host_key_type()
                ),
            ));
        }
        self.rating_range()?;
        self.default_status()?;
        ensure_one_of("reviews.moderator", or(&self.moderator, "null"), &["null", "word_list"])?;
        self.photo_visibility()?;
        self.photo_limit()?;
        self.photo_max_file_size()?;
        self.responsive_widths()?;
        self.accepted_mime_types()?;
        self.banned_words()?;
        Ok(())
    }

    /// The inclusive rating range: `min_rating` 0–255, `max_rating` from `min_rating` (at least
    /// 1) to 255.
    ///
    /// # Errors
    ///
    /// A bound outside its range, or not a whole number.
    pub fn rating_range(&self) -> Result<(i64, i64), ConfigError> {
        let min = integer("reviews.min_rating", &self.min_rating, 1, 0, RATING_CEILING)?;
        let max = integer("reviews.max_rating", &self.max_rating, 5, min.max(1), RATING_CEILING)?;
        Ok((min, max))
    }

    /// Where an undecided review lands.
    ///
    /// # Errors
    ///
    /// A value that isn't a status.
    pub fn default_status(&self) -> Result<ReviewStatus, ConfigError> {
        let value = or(&self.default_status, "pending");
        ensure_one_of("reviews.default_status", value, &["pending", "approved", "rejected"])?;
        Ok(match value {
            "approved" => ReviewStatus::Approved,
            "rejected" => ReviewStatus::Rejected,
            _ => ReviewStatus::Pending,
        })
    }

    /// Whether the word list is the bound moderator.
    pub fn uses_word_list(&self) -> bool {
        or(&self.moderator, "null") == "word_list"
    }

    /// The banned words and phrases, trimmed.
    ///
    /// # Errors
    ///
    /// Never for a comma list: blank entries are dropped, as the PHP config file drops them.
    pub fn banned_words(&self) -> Result<Vec<String>, ConfigError> {
        Ok(self
            .banned_words
            .iter()
            .map(|word| word.trim().to_owned())
            .filter(|word| !word.is_empty())
            .collect())
    }

    /// The photos' bucket; blank reads `photos`.
    pub fn photo_bucket(&self) -> String {
        or(&self.photos_bucket, "photos").to_owned()
    }

    /// The explicit photos disk, or `None` to choose one by visibility.
    pub fn photo_disk(&self) -> Option<String> {
        (!blank(&self.photos_disk)).then(|| self.photos_disk.trim().to_owned())
    }

    /// The private photos' disk; blank reads `local`.
    pub fn private_photo_disk(&self) -> String {
        or(&self.photos_private_disk, "local").to_owned()
    }

    /// Photos per review; 0 means unlimited.
    ///
    /// # Errors
    ///
    /// A negative or junk count.
    pub fn photo_limit(&self) -> Result<u64, ConfigError> {
        let limit = integer("reviews.photos.max", &self.photos_max, 5, 0, i64::MAX)?;
        Ok(u64::try_from(limit).unwrap_or(0))
    }

    /// The largest photo in bytes; 0 means no cap.
    ///
    /// # Errors
    ///
    /// A negative or junk size.
    pub fn photo_max_file_size(&self) -> Result<u64, ConfigError> {
        let size = integer(
            "reviews.photos.max_file_size",
            &self.photos_max_file_size,
            5 * 1024 * 1024,
            0,
            i64::MAX,
        )?;
        Ok(u64::try_from(size).unwrap_or(0))
    }

    /// `public` or `private`.
    ///
    /// # Errors
    ///
    /// Anything else (`privat`), rather than quietly publishing the photos.
    pub fn photo_visibility(&self) -> Result<PhotoVisibility, ConfigError> {
        let value = or(&self.photos_visibility, "public");
        ensure_one_of("reviews.photos.visibility", value, &["public", "private"])?;
        Ok(if value == "private" {
            PhotoVisibility::Private
        } else {
            PhotoVisibility::Public
        })
    }

    /// The accepted mime types; empty accepts any type.
    ///
    /// # Errors
    ///
    /// A blank entry in a non-blank list.
    pub fn accepted_mime_types(&self) -> Result<Vec<String>, ConfigError> {
        strings("reviews.photos.accepted_mime_types", &self.photos_accepted_mime_types)
    }

    /// The responsive widths (first occurrence kept), or `None` for the media library's ladder.
    ///
    /// # Errors
    ///
    /// A width that isn't a positive whole number.
    pub fn responsive_widths(&self) -> Result<Option<Vec<u32>>, ConfigError> {
        if self.photos_responsive_widths.iter().all(|width| blank(width)) {
            return Ok(None);
        }
        let mut widths = Vec::new();
        for width in &self.photos_responsive_widths {
            let parsed = whole(width, 1, i64::from(u32::MAX))
                .and_then(|width| u32::try_from(width).ok())
                .ok_or_else(|| {
                    ConfigError::invalid(
                        "reviews.photos.responsive_widths",
                        width,
                        "expected a list of positive integers",
                    )
                })?;
            if !widths.contains(&parsed) {
                widths.push(parsed);
            }
        }
        Ok(Some(widths))
    }
}

fn or<'a>(value: &'a str, default: &'a str) -> &'a str {
    if blank(value) { default } else { value.trim() }
}

/// A list of non-blank strings; a list of only blanks is empty.
fn strings(key: &str, values: &[String]) -> Result<Vec<String>, ConfigError> {
    if values.iter().all(|value| blank(value)) {
        return Ok(Vec::new());
    }
    values
        .iter()
        .map(|value| {
            if blank(value) {
                Err(ConfigError::invalid(key, value, "expected a list of non-empty strings"))
            } else {
                Ok(value.trim().to_owned())
            }
        })
        .collect()
}
