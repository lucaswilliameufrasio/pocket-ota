use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // A release can be rolled back by deleting its row, but devices that already
    // installed that version keep launching it. This durable record keeps those
    // launches countable without serving the removed release again.
    tx.schema()
        .create("published_versions", |table| {
            table.id();
            table.string("app");
            table.string("platform").length(16);
            table.string("version").length(32);
            table.timestamps();

            table.unique(["app", "platform", "version"]);
        })
        .await?;

    tx.query(
        "INSERT INTO published_versions (app, platform, version, created_at, updated_at) \
         SELECT DISTINCT app, platform, version, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP FROM releases",
    )
    .statement()
    .await?;

    Ok(())
}
