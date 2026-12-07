use app::models::{AppEntry, StringList};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

const TOKEN: &str = "test-admin-token";

async fn seed_app() -> laravel::Result<()> {
    create!(AppEntry {
        slug: "roleta",
        name: "Roleta de Bar",
        platforms: StringList(vec!["ios".into()]),
        channels: StringList(vec!["stable".into()]),
        created_by: Some("test-operator".to_string()),
    })
    .await?;

    Ok(())
}

fn ping(version: &str) -> serde_json::Value {
    json!({ "platform": "ios", "version": version, "native": 2 })
}

#[laravel::test]
async fn launches_are_counted_per_version_and_day(app: Application) -> laravel::Result<()> {
    seed_app().await?;

    for _ in 0..3 {
        app.post("/v1/apps/roleta/telemetry")
            .json(ping("1.7.0"))
            .await
            .assert_no_content();
    }
    app.post("/v1/apps/roleta/telemetry")
        .json(ping("1.6.0"))
        .await
        .assert_no_content();

    app.assert_database_count("adoptions", 2).await;

    app.get("/v1/apps/roleta/adoption")
        .token(TOKEN)
        .await
        .assert_ok()
        .assert_json(json!({
            "data": {
                "launches": 4,
                "versions": [
                    { "platform": "ios", "version": "1.6.0", "hits": 1 },
                    { "platform": "ios", "version": "1.7.0", "hits": 3 },
                ],
            }
        }));

    Ok(())
}

#[laravel::test]
async fn telemetry_for_an_unknown_app_is_silent_and_writes_nothing(app: Application) -> laravel::Result<()> {
    app.post("/v1/apps/nope/telemetry")
        .json(ping("1.7.0"))
        .await
        .assert_no_content();

    app.assert_database_count("adoptions", 0).await;

    Ok(())
}

#[laravel::test]
async fn adoption_is_an_operator_view(app: Application) -> laravel::Result<()> {
    app.get("/v1/apps/roleta/adoption").await.assert_status(401);

    Ok(())
}
