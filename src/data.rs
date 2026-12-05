//! Input and output structs: the PHP twin's DTOs.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use laravel::db;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde::de::{self, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::enums::ModerationDecision;

/// A review's free-form `meta` column: a JSON object. Emptied (by approving a rejected review,
/// which drops its `rejection_reason`), it is stored as `[]`, PHP's empty collection.
#[derive(Debug, Clone, PartialEq, Default, db::Json)]
pub struct Meta(pub Map<String, Value>);

impl Meta {
    /// Meta from key/value pairs.
    pub fn from_pairs<K: Into<String>, V: Into<Value>>(pairs: impl IntoIterator<Item = (K, V)>) -> Self {
        Self(
            pairs
                .into_iter()
                .map(|(key, value)| (key.into(), value.into()))
                .collect(),
        )
    }

    /// The value under `key`.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key)
    }

    /// Whether it holds `key`.
    pub fn has(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }

    /// Whether it is empty.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Serialize for Meta {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0.is_empty() {
            return serializer
                .serialize_seq(Some(0))
                .and_then(serde::ser::SerializeSeq::end);
        }
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (key, value) in &self.0 {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for Meta {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct MetaVisitor;

        impl<'de> Visitor<'de> for MetaVisitor {
            type Value = Meta;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON object or array")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Meta, A::Error> {
                let mut map = Map::new();
                while let Some((key, value)) = access.next_entry::<String, Value>()? {
                    map.insert(key, value);
                }
                Ok(Meta(map))
            }

            // A PHP list (or the empty array) keys its items by position.
            fn visit_seq<A: SeqAccess<'de>>(self, mut access: A) -> Result<Meta, A::Error> {
                let mut map = Map::new();
                let mut index = 0_usize;
                while let Some(value) = access.next_element::<Value>()? {
                    map.insert(index.to_string(), value);
                    index += 1;
                }
                Ok(Meta(map))
            }

            fn visit_unit<E: de::Error>(self) -> Result<Meta, E> {
                Ok(Meta::default())
            }
        }

        deserializer.deserialize_any(MetaVisitor)
    }
}

/// A photo queued on a new review (the PHP `PendingPhoto`), attached inside the create
/// transaction.
#[derive(Clone, PartialEq, Eq)]
pub enum PendingPhoto {
    /// Uploaded bytes, with the client's file name.
    Bytes {
        /// The bytes.
        bytes: Vec<u8>,
        /// The client's file name.
        name: String,
    },
    /// A local file.
    Path(PathBuf),
    /// A remote URL, fetched through the media library's guard.
    Url(String),
    /// A file on a disk (`None`: the default disk), copied.
    Disk {
        /// The path on the disk.
        path: String,
        /// The disk.
        disk: Option<String>,
    },
    /// A draft uploaded earlier, by its token.
    Draft(String),
}

impl fmt::Debug for PendingPhoto {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bytes { bytes, name } => formatter
                .debug_struct("Bytes")
                .field("len", &bytes.len())
                .field("name", name)
                .finish(),
            Self::Path(path) => formatter.debug_tuple("Path").field(path).finish(),
            Self::Url(url) => formatter.debug_tuple("Url").field(url).finish(),
            Self::Disk { path, disk } => formatter
                .debug_struct("Disk")
                .field("path", path)
                .field("disk", disk)
                .finish(),
            Self::Draft(_) => formatter.debug_tuple("Draft").field(&"[redacted]").finish(),
        }
    }
}

/// A new review (the PHP `CreateReviewData`).
#[derive(Debug, Clone, PartialEq)]
#[must_use]
pub struct NewReview {
    /// Who wrote it.
    pub author: ModelRef,
    /// What it is about.
    pub reviewable: ModelRef,
    /// The text.
    pub content: Option<String>,
    /// The title.
    pub title: Option<String>,
    /// The rating; `None` for a text-only review.
    pub rating: Option<i64>,
    /// Free-form data.
    pub meta: Option<Meta>,
    /// Approve it whatever the moderator says.
    pub approved: bool,
    /// A verified purchase or reviewer.
    pub verified: bool,
    /// Photos to attach.
    pub photos: Vec<PendingPhoto>,
}

impl NewReview {
    /// A review of `reviewable` by `author`, with nothing in it yet.
    pub fn new(reviewable: ModelRef, author: ModelRef) -> Self {
        Self {
            author,
            reviewable,
            content: None,
            title: None,
            rating: None,
            meta: None,
            approved: false,
            verified: false,
            photos: Vec::new(),
        }
    }

    /// With `rating`.
    pub fn rating(mut self, rating: impl Into<Option<i64>>) -> Self {
        self.rating = rating.into();
        self
    }

    /// With `title`.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// With `content`.
    pub fn content(mut self, content: impl Into<String>) -> Self {
        self.content = Some(content.into());
        self
    }

    /// With `meta`.
    pub fn meta(mut self, meta: Meta) -> Self {
        self.meta = Some(meta);
        self
    }

    /// Approved whatever the moderator says.
    pub fn approved(mut self) -> Self {
        self.approved = true;
        self
    }

    /// Verified (or not).
    pub fn verified(mut self, verified: bool) -> Self {
        self.verified = verified;
        self
    }

    /// With a photo.
    pub fn photo(mut self, photo: PendingPhoto) -> Self {
        self.photos.push(photo);
        self
    }
}

/// An edit to a review (the PHP `UpdateReviewData`): `None` leaves a field as it is.
#[derive(Debug, Clone, PartialEq, Default)]
#[must_use]
pub struct ReviewChanges {
    /// The new title.
    pub title: Option<String>,
    /// The new text.
    pub content: Option<String>,
    /// The new rating (an edit can't clear a rating).
    pub rating: Option<i64>,
    /// The new meta.
    pub meta: Option<Meta>,
    /// The new verified flag.
    pub verified: Option<bool>,
}

impl ReviewChanges {
    /// No changes yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// A new title.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// New text.
    pub fn content(mut self, content: impl Into<String>) -> Self {
        self.content = Some(content.into());
        self
    }

    /// A new rating.
    pub fn rating(mut self, rating: i64) -> Self {
        self.rating = Some(rating);
        self
    }

    /// New meta.
    pub fn meta(mut self, meta: Meta) -> Self {
        self.meta = Some(meta);
        self
    }

    /// A new verified flag.
    pub fn verified(mut self, verified: bool) -> Self {
        self.verified = Some(verified);
        self
    }
}

/// What a moderator decided, with the reason for a rejection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModerationOutcome {
    /// The decision.
    pub decision: ModerationDecision,
    /// Why (a rejection's reason).
    pub reason: Option<String>,
}

impl ModerationOutcome {
    /// Approve.
    #[must_use]
    pub fn approve() -> Self {
        Self {
            decision: ModerationDecision::Approve,
            reason: None,
        }
    }

    /// Reject, optionally saying why.
    #[must_use]
    pub fn reject(reason: Option<String>) -> Self {
        Self {
            decision: ModerationDecision::Reject,
            reason,
        }
    }

    /// Leave it undecided.
    #[must_use]
    pub fn pending() -> Self {
        Self {
            decision: ModerationDecision::Pending,
            reason: None,
        }
    }
}

/// Approved reviews per rating value. Serializes as PHP's array does: highest rating first, `[]`
/// when empty (and a list when the only rating is 0).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Distribution(pub BTreeMap<i64, u64>);

impl Distribution {
    /// The count for `rating`.
    pub fn get(&self, rating: i64) -> u64 {
        self.0.get(&rating).copied().unwrap_or(0)
    }

    /// `(rating, count)` pairs, highest rating first.
    pub fn descending(&self) -> Vec<(i64, u64)> {
        self.0.iter().rev().map(|(rating, count)| (*rating, *count)).collect()
    }
}

impl Serialize for Distribution {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // PHP encodes an array keyed 0, 1, … in order as a list: after `krsort` only `[]` and
        // `[0 => n]` are.
        let entries = self.descending();
        if entries.is_empty() || (entries.len() == 1 && entries[0].0 == 0) {
            return serializer.collect_seq(entries.iter().map(|(_, count)| count));
        }
        let mut map = serializer.serialize_map(Some(entries.len()))?;
        for (rating, count) in entries {
            map.serialize_entry(&rating.to_string(), &count)?;
        }
        map.end()
    }
}

/// A subject's rating summary (the PHP `RatingSummary`): approved, top-level reviews only.
/// Serializes as its `toArray()`.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct RatingSummary {
    /// The average rating; `None` without a rated review.
    #[serde(serialize_with = "crate::php::serialize_optional_float")]
    pub average: Option<f64>,
    /// How many approved reviews (text-only ones included).
    pub count: u64,
    /// Approved reviews per rating.
    pub distribution: Distribution,
    /// Photos across the approved reviews.
    pub photo_count: u64,
    /// Approved reviews with at least one photo.
    pub reviews_with_photos: u64,
}

/// What a moderator judges (the PHP twin hands its moderator the unsaved `Review` model): a new
/// review (`review` is `None`) or an edit to a stored one, with its author and subject set.
#[derive(Debug, Clone, PartialEq)]
pub struct ReviewSubmission {
    /// The stored review's key; `None` for a new review.
    pub review: Option<i64>,
    /// Who wrote it.
    pub author: Option<ModelRef>,
    /// What it is about.
    pub reviewable: Option<ModelRef>,
    /// The rating.
    pub rating: Option<i64>,
    /// The title.
    pub title: Option<String>,
    /// The text.
    pub content: Option<String>,
    /// The meta.
    pub meta: Option<Meta>,
    /// The verified flag.
    pub verified: bool,
}

impl ReviewSubmission {
    /// A submission with only a title and a content: what a word list reads.
    pub fn text(title: Option<&str>, content: Option<&str>) -> Self {
        Self {
            review: None,
            author: None,
            reviewable: None,
            rating: None,
            title: title.map(str::to_owned),
            content: content.map(str::to_owned),
            meta: None,
            verified: false,
        }
    }
}
