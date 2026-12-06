//! One helpful/unhelpful vote per voter per review.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("review_votes", |table| {
            table.id();
            table.foreign_id("review_id").references("reviews").cascade_on_delete();
            #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
            table.nullable_morphs("voter");
            #[cfg(feature = "uuid-keys")]
            table.nullable_uuid_morphs("voter");
            #[cfg(feature = "ulid-keys")]
            table.nullable_ulid_morphs("voter");
            // true = helpful, false = unhelpful.
            table.boolean("helpful").default("1");
            table.timestamps();
            // One vote per voter per review; re-voting flips the existing row.
            table.unique(["review_id", "voter_type", "voter_id"]);
        })
        .await
}
