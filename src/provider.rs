//! The service provider: config, the API, the moderator, the host model registry, the migrations,
//! the command and the listeners.

use std::fmt;
use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::embed::Embedded;
use laravel::foundation::ServiceProvider;
use media_library_for_rust_laravel::ModelRegistry;
use package_toolkit_for_rust_laravel::config::ConfigError;
use package_toolkit_for_rust_laravel::{reference, translation};

use crate::NAMESPACE;
use crate::config::ReviewsConfig;
use crate::contract::ReviewsApi;
use crate::error::ReviewsError;
use crate::listeners;
use crate::manager::ReviewsManager;
use crate::models::Review;
use crate::moderation::{NullModerator, ReviewModerator, WordListModerator};
use crate::support::hosts::HostModels;
use crate::traits::{CanReview, MaintainsReviewAggregates};
use package_toolkit_for_rust_laravel::database::SoftDeletable;

laravel::db::migrations!(fn migrations = "database/migrations");

static LANG: Embedded = laravel::embed!("resources/lang");

type Registration = Arc<dyn Fn(&HostModels) + Send + Sync>;

/// Registers the package: config, the [`ReviewsApi`], the bundled moderator, the migrations, the
/// `reviews:recount` command, the aggregate and photo listeners, and the host models it locks or
/// recounts.
///
/// ```no_run
/// # use laravel::model::model;
/// # use media_library_for_rust_laravel::MediaLibraryServiceProvider;
/// # use reviews_for_rust_laravel::{CanReview, HasReviews, HostKey, MaintainsReviewAggregates, Review, ReviewsServiceProvider, SoftDeletable};
/// # #[model]
/// # pub struct Product { pub id: HostKey, #[default] pub reviews_count: i64, pub reviews_avg: Option<f64> }
/// # #[model]
/// # pub struct User { pub id: HostKey }
/// # impl HasReviews for Product {}
/// # impl MaintainsReviewAggregates for Product {}
/// # impl SoftDeletable for Product {}
/// # impl CanReview for User {}
/// # fn app(builder: laravel::foundation::ApplicationBuilder) -> laravel::foundation::ApplicationBuilder {
/// builder.with_providers(|providers| {
///     providers.add(MediaLibraryServiceProvider::default().model::<Review>());
///     providers.add(ReviewsServiceProvider::new().author::<User>().aggregates::<Product>());
/// })
/// # }
/// ```
///
/// With photos on (the default), reviews must be registered with the media library's provider:
/// the application refuses to boot otherwise.
#[derive(Clone, Default)]
pub struct ReviewsServiceProvider {
    models: Vec<Registration>,
}

impl fmt::Debug for ReviewsServiceProvider {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ReviewsServiceProvider")
            .field("models", &self.models.len())
            .finish()
    }
}

impl ReviewsServiceProvider {
    /// The provider, with no host models yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers the author model `M`: with `REVIEWS_ONE_PER_AUTHOR` on, a create locks the
    /// author's row (`SELECT … FOR UPDATE`), so one author's concurrent submissions serialise.
    #[must_use]
    pub fn author<M: CanReview>(mut self) -> Self {
        self.models.push(Arc::new(HostModels::register_author::<M>));
        self
    }

    /// Registers the subject model `M`, whose `reviews_count` / `reviews_avg` columns the package
    /// keeps in sync with `REVIEWS_CACHE_AGGREGATES` on (and `reviews:recount` rebuilds). A
    /// trashed `M` ([`SoftDeletable`]) is left out of `reviews:recount`, as in PHP.
    #[must_use]
    pub fn aggregates<M: MaintainsReviewAggregates + SoftDeletable>(mut self) -> Self {
        self.models.push(Arc::new(HostModels::register_aggregates::<M>));
        self
    }
}

impl ServiceProvider for ReviewsServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        package_toolkit_for_rust_laravel::configure(config, env);
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));
        translation::register(NAMESPACE, &LANG);
        reference::register_default(app);
        app.instance_as(Arc::new(ReviewsManager) as Arc<dyn ReviewsApi>);
        let settings = app.config().section::<ReviewsConfig>().clone();
        // The bundled moderator; a host binds its own in `with_services`, which runs later.
        let moderator: Arc<dyn ReviewModerator> = if settings.uses_word_list() {
            Arc::new(WordListModerator::new(settings.banned_words().unwrap_or_default()))
        } else {
            Arc::new(NullModerator)
        };
        app.instance_as(moderator);
        let models = HostModels::default();
        for registration in &self.models {
            registration(&models);
        }
        app.instance(models);
        if settings.cache_aggregates {
            app.events().listen_at_dispatch(listeners::sync_created);
            app.events().listen_at_dispatch(listeners::sync_updated);
            app.events().listen_at_dispatch(listeners::sync_deleted);
        }
        if settings.photos_enabled {
            app.events().listen(listeners::warm_photo_variants);
        }
        if settings.run_migrations {
            app.migrations().add(migrations());
        }
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let settings = app.config().section::<ReviewsConfig>().clone();
        settings.validate().map_err(ReviewsError::InvalidConfiguration)?;
        if settings.photos_enabled {
            let registered = match laravel::resolve::<ModelRegistry>().await {
                Ok(registry) => registry.get(<Review as laravel::model::Model>::META.morph).is_some(),
                Err(_) => false,
            };
            if !registered {
                return Err(ReviewsError::InvalidConfiguration(ConfigError::invalid(
                    "REVIEWS_PHOTOS_ENABLED",
                    "true",
                    "reviews registered with the media library \
                     (MediaLibraryServiceProvider::default().model::<Review>()), or photos off",
                ))
                .into());
            }
        }
        Ok(())
    }
}
