//! The PHP twin's contract fixtures: the reviews tables, the rating aggregates (averages,
//! distributions, cached columns), the word-list moderation and messages, and a fixed scenario's
//! rows, events, JSON resource and orderings.

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use laravel::db;
use laravel::testing::prelude::*;
use package_toolkit_for_rust_laravel::locale;
use reviews_for_rust_laravel::{
    Meta, Review, ReviewChanges, ReviewQuery, ReviewResource, ReviewVote, ReviewsError, WordListModerator, about,
    reviews,
};
use serde_json::{Value, json};

use common::{Catalog, r};

fn sqlite() -> laravel::Result<bool> {
    Ok(db::default_connection()?.driver() == db::Driver::Sqlite)
}

/// Compares byte for byte on SQLite (where the PHP twin wrote the fixture), by content elsewhere:
/// PostgreSQL and MySQL reorder JSON keys.
fn assert_golden(name: &str, actual: &Value) -> laravel::Result<()> {
    if sqlite()? {
        testing_for_rust_laravel::goldens::assert_bytes_match(common::DIR, name, common::php_json(actual).as_bytes());
    } else {
        testing_for_rust_laravel::goldens::assert_json_matches(common::DIR, name, actual);
    }
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_schema_matches_the_php_twin(app: Application) -> laravel::Result<()> {
    let _ = &app;
    // The golden is the PHP twin's SQLite schema; the PostgreSQL leg checks behaviour only.
    if !sqlite()? {
        return Ok(());
    }
    testing_for_rust_laravel::schema::assert_matches_golden(
        common::DIR,
        "contract/schema.sqlite.json",
        &["reviews", "review_votes"],
    )
    .await
}

fn create_aggregates() -> Application {
    common::create_with(&[("REVIEWS_CACHE_AGGREGATES", "true")])
}

fn summary_json(summary: &reviews_for_rust_laravel::RatingSummary) -> laravel::Result<Value> {
    Ok(serde_json::to_value(summary)?)
}

/// The stored average as the PHP twin reads it back: an integer when whole (SQLite's numeric
/// affinity), else the float.
fn stored_average(average: Option<f64>) -> Value {
    match average {
        None => Value::Null,
        // A whole average, as PHP's JSON writes it.
        #[allow(clippy::cast_possible_truncation)]
        Some(value) if value.fract() == 0.0 => json!(value as i64),
        Some(value) => json!(value),
    }
}

#[laravel::test(app = create_aggregates)]
// The scenario mirrors the PHP twin's fixture test step by step.
#[allow(clippy::too_many_lines)]
async fn the_aggregates_match_the_php_twin(app: Application) -> laravel::Result<()> {
    let _ = &app;
    laravel::storage::fake("public")?;
    let sets: [(&str, Vec<Option<i64>>); 8] = [
        ("none", vec![]),
        ("text_only", vec![None]),
        ("one", vec![Some(5)]),
        ("thirds", vec![Some(5), Some(4), Some(4)]),
        ("half", vec![Some(1), Some(2)]),
        (
            "mixed",
            vec![Some(1), Some(2), Some(2), Some(5), Some(5), Some(5), Some(4)],
        ),
        (
            "sevenths",
            vec![Some(1), Some(1), Some(1), Some(1), Some(1), Some(1), Some(2)],
        ),
        ("with_text", vec![Some(3), None, Some(4)]),
    ];
    let api = reviews().await?;
    let mut aggregates = serde_json::Map::new();
    for (name, ratings) in sets {
        let catalog = common::catalog().await?;
        let scope = about(r(&catalog));
        let mut first = None;
        for rating in &ratings {
            let review = scope
                .by(r(&common::member().await?))
                .rating(*rating)
                .content("Approved")
                .approved()
                .create()
                .await?;
            first.get_or_insert(review);
        }
        scope
            .by(r(&common::member().await?))
            .rating(1)
            .content("Pending")
            .create()
            .await?;
        let rejected = scope
            .by(r(&common::member().await?))
            .rating(1)
            .content("Rejected")
            .create()
            .await?;
        api.reject(&rejected, Some("Spam".to_owned())).await?;
        if let Some(first) = first {
            api.respond(&first, &r(&common::member().await?), "Thanks".to_owned(), None)
                .await?;
        }
        let stored = Catalog::query().find(catalog.id).await?.expect("stored");
        aggregates.insert(
            name.to_owned(),
            json!({
                "ratings": ratings,
                "summary": summary_json(&scope.summary().await?)?,
                "reviews_count": stored.reviews_count,
                "reviews_avg": stored_average(stored.stored_average().await?),
            }),
        );
    }

    // Photos count on approved, top-level reviews only: 2 + 1 on two approved reviews, 1 on a
    // pending one.
    let catalog = common::catalog().await?;
    let scope = about(r(&catalog));
    let photo = |name: &str| (common::jpeg(40, 30), name.to_owned());
    let (a, b, c, d) = (photo("a.jpg"), photo("b.jpg"), photo("c.jpg"), photo("d.jpg"));
    scope
        .by(r(&common::member().await?))
        .rating(5)
        .with_photo(a.0, a.1)
        .with_photo(b.0, b.1)
        .approved()
        .create()
        .await?;
    scope
        .by(r(&common::member().await?))
        .rating(3)
        .with_photo(c.0, c.1)
        .approved()
        .create()
        .await?;
    scope
        .by(r(&common::member().await?))
        .rating(4)
        .approved()
        .create()
        .await?;
    scope
        .by(r(&common::member().await?))
        .rating(1)
        .with_photo(d.0, d.1)
        .create()
        .await?;
    aggregates.insert(
        "photos".to_owned(),
        json!({"ratings": [5, 3, 4], "summary": summary_json(&scope.summary().await?)?}),
    );

    // The cached average is stored with the column's precision off SQLite.
    if sqlite()? {
        assert_golden("contract/aggregates.json", &Value::Object(aggregates))?;
    } else {
        let mut golden = testing_for_rust_laravel::goldens::json(common::DIR, "contract/aggregates.json");
        for (name, set) in golden.as_object_mut().into_iter().flatten() {
            if let (Some(set), Some(actual)) = (set.as_object_mut(), aggregates.get(name)) {
                set.remove("reviews_avg");
                assert_eq!(
                    Some(&Value::Object(set.clone())),
                    actual
                        .as_object()
                        .map(|actual| {
                            let mut actual = actual.clone();
                            actual.remove("reviews_avg");
                            Value::Object(actual)
                        })
                        .as_ref(),
                    "aggregates set {name}"
                );
            }
        }
    }
    Ok(())
}

#[laravel::test(app = common::create)]
// Translations need the application the test macro builds, which takes an async test.
#[allow(clippy::unused_async)]
async fn the_moderation_and_messages_match_the_php_twin(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let moderator = WordListModerator::new(["rip off", "f*ck", "idiót", "***", "Дурак", "  spam  "]);
    let texts: [(Option<&str>, Option<&str>); 14] = [
        (None, Some("What a rip off")),
        (None, Some("ripoff")),
        (None, Some("trip offer")),
        (Some("F*CK"), Some("this")),
        (None, Some("You IDIÓT!")),
        (None, Some("idiot")),
        (None, Some("Ty id\u{0069}\u{0301}ot")),
        (None, Some("You idio\u{0301}t")),
        (None, Some("Ты дурак")),
        (Some("Spam"), None),
        (None, Some("spammer")),
        (None, Some("***")),
        (None, Some("   ")),
        (Some("Great"), Some("Loved it")),
    ];
    let moderation: Vec<Value> = texts
        .iter()
        .map(|(title, content)| {
            let outcome = moderator.decide(*title, *content);
            json!({
                "title": title,
                "content": content,
                "decision": outcome.decision.as_str(),
                "reason": outcome.reason,
            })
        })
        .collect();
    let mut messages = serde_json::Map::new();
    for code in ["en", "sk"] {
        let lines = locale::using(code, || {
            json!({
                "out_of_range": ReviewsError::InvalidRating { given: 6, min: 1, max: 5 }.to_string(),
                "empty": ReviewsError::Empty.to_string(),
                "duplicate": ReviewsError::Duplicate.to_string(),
                "banned_word": package_toolkit_for_rust_laravel::translation::trans("reviews::messages.review.banned_word"),
                "too_many_1": ReviewsError::TooManyPhotos { max: 1 }.to_string(),
                "too_many_3": ReviewsError::TooManyPhotos { max: 3 }.to_string(),
                "too_many_5": ReviewsError::TooManyPhotos { max: 5 }.to_string(),
                "photos_disabled": ReviewsError::PhotosDisabled.to_string(),
            })
        });
        messages.insert(code.to_owned(), lines);
    }
    let actual = json!({"moderation": moderation, "messages": messages});
    testing_for_rust_laravel::goldens::assert_bytes_match(
        common::DIR,
        "contract/moderation.json",
        common::php_json(&actual).as_bytes(),
    );
    Ok(())
}

fn create_wire() -> Application {
    common::recording(common::configure_with(
        common::provider(),
        &[("REVIEWS_ONE_PER_AUTHOR", "true")],
    ))
    .create()
}

fn at(app: &Application, moment: &str) -> laravel::Result<()> {
    app.travel_to(moment.parse::<laravel::time::Timestamp>()?);
    Ok(())
}

fn error_of<T: std::fmt::Debug>(result: Result<T, ReviewsError>) -> String {
    match result {
        Err(error) => error.to_string(),
        Ok(value) => panic!("expected the call to fail, got {value:?}"),
    }
}

fn relative(id: Option<i64>, base: i64) -> Value {
    id.map_or(Value::Null, |id| json!(id - base + 1))
}

fn iso(moment: Option<laravel::time::Timestamp>) -> Value {
    moment.map_or(Value::Null, |moment| {
        json!(moment.strftime("%Y-%m-%dT%H:%M:%S+00:00").to_string())
    })
}

#[laravel::test(app = create_wire)]
// The scenario mirrors the PHP twin's fixture test step by step.
#[allow(clippy::too_many_lines, clippy::similar_names, clippy::items_after_statements)]
async fn the_wire_matches_the_php_twin(app: Application) -> laravel::Result<()> {
    common::EVENTS.lock().expect("lock").clear();
    at(&app, "2026-01-02T03:04:05Z")?;
    let api = reviews().await?;
    let catalog = common::catalog().await?;
    let scope = about(r(&catalog));
    let (alice, bob, carol, owner) = (
        common::member().await?,
        common::member().await?,
        common::member().await?,
        common::member().await?,
    );
    let voters = [common::voter().await?, common::voter().await?, common::voter().await?];

    let first = scope
        .by(r(&alice))
        .rating(4)
        .title("Solid")
        .content("Works well")
        .meta(Meta::from_pairs([("source", "web")]))
        .create()
        .await?;
    at(&app, "2026-01-02T03:05:05Z")?;
    let second = scope
        .by(r(&bob))
        .rating(2)
        .content("Meh")
        .approved()
        .verified()
        .create()
        .await?;
    at(&app, "2026-01-02T03:06:05Z")?;
    let third = scope.by(r(&carol)).content("No stars, just words").create().await?;

    let errors = json!({
        "duplicate": error_of(scope.by(r(&alice)).rating(5).create().await),
        "out_of_range": error_of(scope.by(r(&owner)).rating(9).create().await),
        "empty": error_of(scope.by(r(&owner)).content("   ").create().await),
    });

    at(&app, "2026-01-02T04:00:00Z")?;
    let first = api.approve(&first).await?;
    let first = api
        .update(&first, ReviewChanges::new().content("Works well, still"))
        .await?;
    let first = api.approve(&first).await?;
    let third = api.reject(&third, Some("Off topic".to_owned())).await?;
    let third = api.approve(&third).await?;
    let first = api.verify(&first).await?;
    let first = api.verify(&first).await?;
    let second = api.unverify(&second).await?;
    let second = api.update(&second, ReviewChanges::new().verified(true)).await?;
    let _ = third;

    at(&app, "2026-01-02T05:00:00Z")?;
    api.respond(&first, &r(&owner), "Thank you!".to_owned(), Some("Owner".to_owned()))
        .await?;
    api.vote(&first, &r(&voters[0]), true).await?;
    api.vote(&first, &r(&voters[1]), true).await?;
    api.vote(&first, &r(&voters[2]), false).await?;
    api.vote(&second, &r(&voters[0]), false).await?;
    api.vote(&second, &r(&voters[1]), false).await?;
    api.vote(&first, &r(&voters[2]), true).await?;
    api.remove_vote(&first, &r(&voters[1])).await?;
    let removed_nothing = api.remove_vote(&first, &r(&voters[1])).await?;

    let doomed = scope.by(r(&owner)).rating(1).content("Gone").create().await?;
    api.delete(&doomed).await?;

    let review_base = first.id;
    let vote_base = ReviewVote::query().min::<i64>(ReviewVote::id).await?.unwrap_or(0);
    let (member_base, voter_base, catalog_base) = (alice.id, voters[0].id, catalog.id);

    let events: Vec<Value> = common::EVENTS
        .lock()
        .expect("lock")
        .iter()
        .cloned()
        .map(|mut event| {
            for key in ["review", "parent", "response"] {
                if let Some(id) = event.get(key).and_then(Value::as_i64) {
                    event[key] = relative(Some(id), review_base);
                }
            }
            if let Some(id) = event.get("vote").and_then(Value::as_i64) {
                event["vote"] = relative(Some(id), vote_base);
            }
            if let Some(id) = event.get("voter").and_then(Value::as_i64) {
                event["voter"] = relative(Some(id), voter_base);
            }
            event
        })
        .collect();

    let rows: Vec<Value> = Review::query()
        .order_by(Review::id.asc())
        .get()
        .await?
        .into_iter()
        .map(|review| {
            json!({
                "id": relative(Some(review.id), review_base),
                "parent_id": relative(review.parent_id, review_base),
                "reviewable": relative(review.reviewable_id, catalog_base),
                "author": relative(review.author_id, member_base),
                "rating": review.rating,
                "status": review.status,
                "verified": review.verified,
                "title": review.title,
                "content": review.content,
                "meta": review.meta,
                "helpful_count": review.helpful_count,
                "unhelpful_count": review.unhelpful_count,
                "approved_at": iso(review.approved_at),
                "created_at": iso(review.created_at),
                "updated_at": iso(review.updated_at),
                "deleted_at": iso(review.deleted_at),
            })
        })
        .collect();

    let votes: Vec<Value> = ReviewVote::query()
        .order_by(ReviewVote::id.asc())
        .get()
        .await?
        .into_iter()
        .map(|vote| {
            json!({
                "id": relative(Some(vote.id), vote_base),
                "review": relative(Some(vote.review_id), review_base),
                "voter": relative(vote.voter_id, voter_base),
                "helpful": vote.helpful,
            })
        })
        .collect();

    fn relative_resource(mut resource: Value, bases: (i64, i64, i64)) -> Value {
        let (review, member, catalog) = bases;
        resource["id"] = relative(resource["id"].as_i64(), review);
        resource["parent_id"] = relative(resource["parent_id"].as_i64(), review);
        resource["author"]["id"] = relative(resource["author"]["id"].as_i64(), member);
        resource["reviewable"]["id"] = relative(resource["reviewable"]["id"].as_i64(), catalog);
        if let Some(responses) = resource.get_mut("responses").and_then(Value::as_array_mut) {
            for response in responses.iter_mut() {
                *response = relative_resource(response.take(), bases);
            }
        }
        resource
    }
    let bases = (review_base, member_base, catalog_base);
    let loaded = Review::query().find(first.id).await?.expect("stored");
    let resource = relative_resource(
        serde_json::to_value(ReviewResource::with_responses(&loaded).await?)?,
        bases,
    );
    let plain_review = Review::query().find(second.id).await?.expect("stored");
    let plain = relative_resource(serde_json::to_value(ReviewResource::new(&plain_review).await?)?, bases);
    testing_for_rust_laravel::json::assert_no_class_names(&resource);

    let ids = |reviews: Vec<Review>| -> Value {
        Value::Array(
            reviews
                .into_iter()
                .map(|review| relative(Some(review.id), review_base))
                .collect(),
        )
    };
    let orderings = json!({
        "latest_first": ids(scope.query()?.latest_first().order_by(Review::id.asc()).get().await?),
        "most_helpful": ids(scope.query()?.most_helpful().order_by(Review::id.asc()).get().await?),
        "approved": ids(scope.query()?.filter(Review::approved()).order_by(Review::id.asc()).get().await?),
        "responses": ids(
            Review::query()
                .filter(Review::responses() & Review::kept())
                .order_by(Review::id.asc())
                .get()
                .await?
        ),
    });

    let actual = json!({
        "statuses": ["pending", "approved", "rejected"],
        "errors": errors,
        "remove_vote_without_a_vote": removed_nothing,
        "events": events,
        "reviews": rows,
        "votes": votes,
        "resource": resource,
        "resource_without_responses": plain,
        "orderings": orderings,
        "summary": serde_json::to_value(scope.summary().await?)?,
    });
    assert_golden("contract/wire.json", &actual)
}
