use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // Who registered the app and who published each release. The value is an
    // operator label, not an identity: a single token cannot prove who used it.
    tx.schema()
        .alter("apps", |table| {
            table.string("created_by").nullable();
        })
        .await?;

    tx.schema()
        .alter("releases", |table| {
            table.string("published_by").nullable();
        })
        .await
}
