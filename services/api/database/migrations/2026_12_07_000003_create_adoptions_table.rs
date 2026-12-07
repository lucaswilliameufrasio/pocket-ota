use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // One row per app/platform/version/native per day. No install id: the
    // counter answers "how many launches" without tracking a device.
    tx.schema()
        .create("adoptions", |table| {
            table.id();
            table.string("app");
            table.string("platform").length(16);
            table.string("version").length(32);
            table.integer("native");
            table.date("day");
            table.big_integer("hits").default(0);
            table.timestamps();

            table.unique(["app", "platform", "version", "native", "day"]);
            table.index(["app", "day"]);
        })
        .await
}
