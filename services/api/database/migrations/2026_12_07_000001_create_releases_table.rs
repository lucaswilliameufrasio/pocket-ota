use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("releases", |table| {
            table.id();
            table.string("app");
            table.string("platform").length(16);
            table.string("channel").length(32).default("stable");
            table.string("version").length(32);
            table.integer("min_native").default(0);
            table.string("sha256").length(64);
            table.big_integer("size");
            table.boolean("mandatory").default(false);
            table.string("notes").length(500).nullable();
            table.timestamp("published_at");
            table.timestamps();

            table.unique(["app", "platform", "channel", "version"]);
            table.index(["app", "platform", "channel"]);
        })
        .await
}
