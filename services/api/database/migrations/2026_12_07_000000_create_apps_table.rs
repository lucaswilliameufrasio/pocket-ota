use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // Apps are registered once, by an operator. Publishing picks from this
    // registry instead of trusting a hand-typed slug: a typo would silently
    // create a new app whose manifest nobody reads.
    tx.schema()
        .create("apps", |table| {
            table.id();
            table.string("slug").unique();
            table.string("name");
            table.json("platforms");
            table.json("channels");
            table.timestamps();
        })
        .await
}
