//! The host models registered with the provider: the authors whose rows a one-review-per-author
//! create locks, and the subjects whose cached aggregate columns the package keeps in sync.

use std::collections::BTreeMap;
use std::pin::Pin;
use std::sync::RwLock;

use laravel::db::col;
use laravel::model::Model;
use package_toolkit_for_rust_laravel::database::{self, SoftDeletable};
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::error::ReviewsError;
use crate::keys::{self, HostKey};
use crate::traits::MaintainsReviewAggregates;

type Boxed<T> = Pin<Box<dyn Future<Output = laravel::Result<T>> + Send>>;
/// Locks the row keyed `id` `FOR UPDATE`: whether it exists.
type LockFn = fn(HostKey) -> Boxed<bool>;
/// Recounts the aggregates of the row keyed `id`.
type RecountFn = fn(HostKey) -> Boxed<()>;
/// Recounts every row of the model: how many.
type RecountAllFn = fn() -> Boxed<u64>;

/// A registered author model: how to lock its row, and the connection its model names.
#[derive(Clone, Copy)]
struct Author {
    lock: LockFn,
    connection: Option<&'static str>,
}

#[derive(Clone, Copy)]
struct Aggregates {
    recount: RecountFn,
    recount_all: RecountAllFn,
}

/// The registry, one entry per morph name.
#[derive(Default)]
pub struct HostModels {
    authors: RwLock<BTreeMap<&'static str, Author>>,
    aggregates: RwLock<BTreeMap<&'static str, Aggregates>>,
}

impl std::fmt::Debug for HostModels {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let authors: Vec<&str> = self
            .authors
            .read()
            .map_or_else(|_| Vec::new(), |entries| entries.keys().copied().collect());
        let aggregates: Vec<&str> = self
            .aggregates
            .read()
            .map_or_else(|_| Vec::new(), |entries| entries.keys().copied().collect());
        formatter
            .debug_struct("HostModels")
            .field("authors", &authors)
            .field("aggregates", &aggregates)
            .finish()
    }
}

impl HostModels {
    /// Registers the author model `M`.
    pub(crate) fn register_author<M: Model<Key = HostKey>>(&self) {
        if let Ok(mut entries) = self.authors.write() {
            entries.insert(
                M::META.morph,
                Author {
                    lock: lock::<M>,
                    connection: M::META.connection,
                },
            );
        }
    }

    /// Registers the subject model `M`, whose aggregate columns the package maintains.
    pub(crate) fn register_aggregates<M: MaintainsReviewAggregates + SoftDeletable>(&self) {
        if let Ok(mut entries) = self.aggregates.write() {
            entries.insert(
                M::META.morph,
                Aggregates {
                    recount: crate::support::aggregates::recount_boxed::<M>,
                    recount_all: crate::support::aggregates::recount_all_boxed::<M>,
                },
            );
        }
    }

    /// Locks `author`'s row for the rest of the enclosing transaction.
    ///
    /// # Errors
    ///
    /// `UnregisteredAuthor` when its model isn't registered (the lock is what makes the
    /// one-review rule hold under concurrency), `UnsupportedKey` for a key this build doesn't store.
    pub(crate) async fn lock_author(&self, author: &ModelRef) -> Result<(), ReviewsError> {
        let id = key(author)?;
        let entry = self
            .authors
            .read()
            .ok()
            .and_then(|entries| entries.get(author.kind.as_str()).copied());
        match entry {
            // A missing row has nothing to lock: the PHP twin skips an unsaved author too.
            Some(author) => Ok((author.lock)(id).await.map(|_| ())?),
            None => Err(ReviewsError::UnregisteredAuthor {
                morph: author.kind.clone(),
            }),
        }
    }

    /// The connection `author`'s model reads and writes through, when it isn't the default one:
    /// its row lock lasts only as long as a transaction on that connection.
    pub(crate) fn author_connection(&self, author: &ModelRef) -> Option<&'static str> {
        let connection = self
            .authors
            .read()
            .ok()
            .and_then(|entries| entries.get(author.kind.as_str()).and_then(|entry| entry.connection))?;
        (connection != laravel::db::manager().default_connection_name()).then_some(connection)
    }

    /// Whether `subject`'s model keeps cached aggregates.
    pub(crate) fn maintains(&self, morph: &str) -> bool {
        self.aggregates.read().is_ok_and(|entries| entries.contains_key(morph))
    }

    /// Recounts `subject`'s aggregates; nothing when its model isn't registered.
    pub(crate) async fn recount(&self, subject: &ModelRef) -> Result<bool, ReviewsError> {
        let id = key(subject)?;
        let entry = self
            .aggregates
            .read()
            .ok()
            .and_then(|entries| entries.get(subject.kind.as_str()).copied());
        match entry {
            Some(aggregates) => {
                (aggregates.recount)(id).await?;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// Recounts every row of the subject model `morph`: how many, or `None` when it isn't
    /// registered.
    pub(crate) async fn recount_all(&self, morph: &str) -> Result<Option<u64>, ReviewsError> {
        let entry = self
            .aggregates
            .read()
            .ok()
            .and_then(|entries| entries.get(morph).copied());
        match entry {
            Some(aggregates) => Ok(Some((aggregates.recount_all)().await?)),
            None => Ok(None),
        }
    }
}

fn lock<M: Model<Key = HostKey>>(id: HostKey) -> Boxed<bool> {
    Box::pin(async move {
        let query = database::query::<M>()
            .filter(col(format!("{}.{}", M::META.table, M::META.key.name())).eq(id))
            .lock_for_update();
        Ok(query.first().await?.is_some())
    })
}

/// The key of `model` as this build stores it ([`HostKey`]), in its canonical spelling only:
/// `"05"` never names row 5.
pub(crate) fn key(model: &ModelRef) -> Result<HostKey, ReviewsError> {
    keys::parse(&model.id).ok_or_else(|| ReviewsError::UnsupportedKey(model.clone()))
}

/// The registry in the container; an empty one before the provider registered it.
pub(crate) async fn registry() -> laravel::container::Inject<HostModels> {
    match package_toolkit_for_rust_laravel::app::resolve::<HostModels>().await {
        Ok(models) => models,
        Err(_) => laravel::container::Inject::from(std::sync::Arc::new(HostModels::default())),
    }
}
