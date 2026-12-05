//! Moderators: what decides a written or edited review's status.

use icu_normalizer::ComposingNormalizerBorrowed;
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::translation;
use regex::Regex;

use crate::data::{ModerationOutcome, ReviewSubmission};

/// Decides the fate of a review whose rating or text was just written: approve, reject
/// (optionally with a reason), or leave it undecided for a person (the PHP `ReviewModerator`).
///
/// Called with the submission, author and subject set. Two moments reach it: a new review
/// (`review` is `None`), and an edit to a stored review's rating, title or content. Rejected
/// reviews and owner responses are never re-moderated.
///
/// Bind your own in the application's services; it replaces the bundled one:
///
/// ```no_run
/// # use std::sync::Arc;
/// # use package_toolkit_for_rust_laravel::async_trait;
/// # use reviews_for_rust_laravel::{ModerationOutcome, ReviewModerator, ReviewSubmission};
/// struct MyModerator;
///
/// #[async_trait]
/// impl ReviewModerator for MyModerator {
///     async fn moderate(&self, review: &ReviewSubmission) -> ModerationOutcome {
///         if review.rating == Some(1) { ModerationOutcome::pending() } else { ModerationOutcome::approve() }
///     }
/// }
///
/// # fn services(app: laravel::foundation::ApplicationBuilder) -> laravel::foundation::ApplicationBuilder {
/// app.with_services(|app| {
///     app.instance_as(Arc::new(MyModerator) as Arc<dyn ReviewModerator>);
/// })
/// # }
/// ```
#[async_trait]
pub trait ReviewModerator: Send + Sync {
    /// The decision about `review`.
    async fn moderate(&self, review: &ReviewSubmission) -> ModerationOutcome;
}

/// The default moderator: every review is left to the configured default status (pending unless
/// auto-approve is on).
#[derive(Debug, Clone, Copy, Default)]
pub struct NullModerator;

#[async_trait]
impl ReviewModerator for NullModerator {
    async fn moderate(&self, _review: &ReviewSubmission) -> ModerationOutcome {
        ModerationOutcome::pending()
    }
}

/// Rejects a review whose title or content contains a banned word or phrase (case-insensitive,
/// whole words); anything clean is left pending.
///
/// An entry is split into words like the text, so a phrase or a punctuated entry (`rip off`,
/// `f*ck`) matches as a run of consecutive words: `What a rip off` is rejected, `ripoff` and
/// `trip offer` are not. An entry with no word in it (`***`) is dropped. A word is a run of
/// letters (with their combining marks), digits and underscores in any script; text and entries
/// are composed to NFC and lower-cased first, so a decomposed spelling matches too.
#[derive(Debug, Clone, Default)]
pub struct WordListModerator {
    banned: Vec<Vec<String>>,
}

impl WordListModerator {
    /// A moderator for `banned` words and phrases.
    pub fn new<I, S>(banned: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let banned = banned
            .into_iter()
            .map(|entry| words(&normalize(entry.as_ref().trim())))
            .filter(|words| !words.is_empty())
            .collect();
        Self { banned }
    }

    /// The decision for a title and a content.
    pub fn decide(&self, title: Option<&str>, content: Option<&str>) -> ModerationOutcome {
        if self.banned.is_empty() {
            return ModerationOutcome::pending();
        }
        let text = format!("{} {}", title.unwrap_or_default(), content.unwrap_or_default());
        let haystack = normalize(text.trim());
        if haystack.is_empty() {
            return ModerationOutcome::pending();
        }
        let words = words(&haystack);
        if self.banned.iter().any(|phrase| contains(&words, phrase)) {
            return ModerationOutcome::reject(Some(translation::trans("reviews::messages.review.banned_word")));
        }
        ModerationOutcome::pending()
    }
}

#[async_trait]
impl ReviewModerator for WordListModerator {
    async fn moderate(&self, review: &ReviewSubmission) -> ModerationOutcome {
        self.decide(review.title.as_deref(), review.content.as_deref())
    }
}

/// NFC-composed and lower-cased (Rust strings are valid UTF-8, so there is nothing to scrub).
fn normalize(text: &str) -> String {
    ComposingNormalizerBorrowed::new_nfc().normalize(text).to_lowercase()
}

fn words(text: &str) -> Vec<String> {
    static SEPARATORS: std::sync::LazyLock<Option<Regex>> =
        std::sync::LazyLock::new(|| Regex::new(r"[^\p{L}\p{M}\p{N}_]+").ok());
    match SEPARATORS.as_ref() {
        Some(separators) => separators
            .split(text)
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect(),
        None => vec![text.to_owned()],
    }
}

fn contains(words: &[String], phrase: &[String]) -> bool {
    !phrase.is_empty() && words.windows(phrase.len()).any(|window| window == phrase)
}
