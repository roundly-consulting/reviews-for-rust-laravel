//! The host fixtures: `entities` (members and voters) and `catalogs` with the aggregate columns the
//! PHP twin's stub adds.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("entities", |table| {
            table.id();
        })
        .await?;
    tx.schema()
        .create("catalogs", |table| {
            table.id();
            table.integer("reviews_count").unsigned().default("0");
            table.decimal("reviews_avg", 8, 4).nullable();
            table.timestamp("deleted_at").nullable();
        })
        .await
}
