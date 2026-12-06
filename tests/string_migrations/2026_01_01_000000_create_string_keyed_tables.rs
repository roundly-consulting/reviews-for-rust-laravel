//! Host tables keyed by the build's key type: `entities` (members) and `catalogs`, with the
//! aggregate columns the PHP twin's stub adds.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("entities", |table| {
            #[cfg(feature = "uuid-keys")]
            table.uuid("id").primary();
            #[cfg(feature = "ulid-keys")]
            table.ulid("id").primary();
        })
        .await?;
    tx.schema()
        .create("catalogs", |table| {
            #[cfg(feature = "uuid-keys")]
            table.uuid("id").primary();
            #[cfg(feature = "ulid-keys")]
            table.ulid("id").primary();
            table.integer("reviews_count").unsigned().default("0");
            table.decimal("reviews_avg", 8, 4).nullable();
        })
        .await
}
