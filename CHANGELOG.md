# Changelog

All notable changes to `reviews-for-rust-laravel` are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## 0.2.0 - 2026-12-17

### Changed

- Builds on Laravel Rust 0.4 (`laravel-rust = "0.4"`) and the 0.2 roundly crates.
- **Breaking:** with `ulid-keys`, `HostKey` is `laravel::str::Ulid` (the toolkit's `LowerUlid` is gone).
  It still binds, stores and prints lower case, as PHP's `HasUlids` writes it; mixed-case keys stay
  refused (`UnsupportedKey`).

## 0.1.0 - 2026-12-16

### Changed

- Builds on Laravel Rust 0.3 (`laravel-rust = "0.3"`); migrations take 0.3's `Transaction`.
- With `ulid-keys`, `HostKey` is the toolkit's `LowerUlid`: `reviewable_id`, `author_id` and `voter_id`
  are bound and stored lower case, as PHP's `HasUlids` writes them, so rows the PHP twin wrote match on
  PostgreSQL and SQLite and `recount_all` walks them.
- `.aggregates::<M>()` takes an `M: SoftDeletable` (re-exported from the toolkit): `recount_all`
  (`reviews:recount`) skips a trashed subject, as PHP's `query()->chunkById()` under `SoftDeletes`.
- `reviews()` and `ReviewsManager` return an error instead of panicking outside a running
  application.
- Host keys are read only in their canonical spelling: the string `"7"` is the integer `7`, and
  `"07"`, `"+7"` or `" 7"` are refused (`UnsupportedKey`).
- `PendingPhoto`, `ModelRef`, `RefKey`, `async_trait` and the enums' `Helpers` are re-exported at the
  crate root; the README installs with plain `cargo add` lines.
- CI runs the doctests.

### Added

- UUID and ULID host keys, as in PHP: the `uuid-keys` / `ulid-keys` features retype the
  reviewable, author and voter columns (`REVIEWS_KEY_TYPE`, `HostKey`, `host_key_type()`); a
  mismatched variable stops the boot. CI runs both builds on SQLite and PostgreSQL.
- Reviews of any host model, by any host model (`{type, id}` references), with the PHP twin's
  `reviews` and `review_votes` tables.
- `about(subject).by(author)` builder and `HasReviews::add_review`; `REVIEWS_ONE_PER_AUTHOR`
  enforced under concurrency by locking the author's row (authors registered with
  `ReviewsServiceProvider::author`).
- Moderation: the null and word-list moderators (`REVIEWS_MODERATOR`, `REVIEWS_BANNED_WORDS`), a
  host `ReviewModerator`, auto-approve, a default status and re-moderation of edits.
- Approve, reject (with a reason), verify, owner responses, helpful votes (one per voter, flipped on
  re-vote), soft delete, restore and force delete.
- Rating reads: average, count, distribution, photo counts and `RatingSummary`, byte-for-byte with
  the PHP twin; `latest_first` and `most_helpful` orderings.
- Cached `reviews_count` / `reviews_avg` columns kept in sync for subjects registered with
  `ReviewsServiceProvider::aggregates`, and `laravel reviews:recount <morph>`.
- Review photos through the media library: limits, mime types, sizes, private photos on a private
  disk with signed URLs, responsive widths, variants warmed on approval.
- `ReviewResource` (authors and subjects through the reference renderer), the events, `ReviewsFake`
  and en + sk messages.

### Fixed

- On MySQL, photo counts no longer fail with "Illegal mix of collations" when the connection's
  collation differs from the `media` table's: the review key cast carries `collate utf8mb4_bin`.
- The aggregate recount runs its transaction, subject row lock and write on the subject model's own
  connection, like PHP, instead of the default one.
- With `REVIEWS_ONE_PER_AUTHOR` on, an author model on another connection keeps its row lock for
  the whole create: the write runs inside a transaction on that connection too.
- `ReviewsError::Media` answers with the media library error's own HTTP status (404 for an unknown
  draft token, 410 for an expired one, 500 for a storage fault) instead of always 422.
- Force-deleting a review also deletes its trashed photos (rows and files); `clear` had skipped
  them.
- `ReviewsFake` records a vote or a removed vote with the review's new helpful/unhelpful counts,
  as `ReviewVoted` and the PHP fake do, not the caller's stale copy.
