//! One row per review or owner response: the subject, the author, the rating and text, the
//! moderation status, the verified flag, the helpful tallies and the soft-delete stamp.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("reviews", |table| {
            table.id();
            // An owner response is a review row tied to the review it answers. The PHP twin's
            // 0003 switched this key to cascade; a new table gets the cascade straight away.
            table
                .foreign_id("parent_id")
                .nullable()
                .references("reviews")
                .cascade_on_delete();
            #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
            table.nullable_morphs("reviewable");
            #[cfg(feature = "uuid-keys")]
            table.nullable_uuid_morphs("reviewable");
            #[cfg(feature = "ulid-keys")]
            table.nullable_ulid_morphs("reviewable");
            #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
            table.nullable_morphs("author");
            #[cfg(feature = "uuid-keys")]
            table.nullable_uuid_morphs("author");
            #[cfg(feature = "ulid-keys")]
            table.nullable_ulid_morphs("author");
            // Null: a text-only review.
            table.tiny_integer("rating").unsigned().nullable().index();
            table.string("status").default("pending").index();
            // Quoted, as the PHP twin writes it: the schema golden compares the DDL default.
            table.boolean("verified").default("0").index();
            table.string("title").nullable();
            table.text("content").nullable();
            table.jsonb("meta").nullable();
            table.integer("helpful_count").unsigned().default("0");
            table.integer("unhelpful_count").unsigned().default("0");
            table.timestamp("approved_at").nullable();
            table.timestamps();
            table.soft_deletes();
            table.index(["reviewable_type", "reviewable_id", "status"]);
        })
        .await
}
