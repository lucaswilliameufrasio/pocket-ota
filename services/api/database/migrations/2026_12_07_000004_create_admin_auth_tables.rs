use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // Operator sessions. The token is shown once; only its hash is stored, so a
    // database dump cannot be replayed as a login.
    tx.schema()
        .create("admin_sessions", |table| {
            table.id();
            table.string("token_hash").length(64).unique();
            table.string("email");
            table.string("provider").length(32);
            table.timestamp("expires_at").index();
            table.timestamp("created_at");
        })
        .await?;

    // One-time magic-link tokens, also stored hashed and short lived.
    tx.schema()
        .create("login_tokens", |table| {
            table.id();
            table.string("token_hash").length(64).unique();
            table.string("email");
            table.timestamp("expires_at");
            table.timestamp("used_at").nullable();
            table.timestamp("created_at");
        })
        .await
}
