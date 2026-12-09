use app::models::{AppEntry, Release, StringList};
use laravel::db;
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

    for version in ["1.7.0", "1.6.0"] {
        create!(Release {
            app: "roleta",
            platform: "ios",
            channel: "stable",
            version,
            min_native: 1,
            sha256: "ab".repeat(32),
            size: 8888,
            mandatory: false,
            notes: None,
            published_at: laravel::now(),
        })
        .await?;
        db::table("published_versions")
            .insert_or_ignore(db::values! {
                app: "roleta",
                platform: "ios",
                version: version,
                created_at: laravel::now().timestamp(),
                updated_at: laravel::now().timestamp()
            })
            .await?;
    }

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

#[laravel::test]
async fn telemetry_for_an_unpublished_version_is_silent(app: Application) -> laravel::Result<()> {
    seed_app().await?;

    app.post("/v1/apps/roleta/telemetry")
        .json(ping("9.9.9"))
        .await
        .assert_no_content();

    app.assert_database_count("adoptions", 0).await;

    Ok(())
}

#[laravel::test]
async fn malformed_telemetry_is_rejected_without_writing(app: Application) -> laravel::Result<()> {
    seed_app().await?;

    app.post("/v1/apps/roleta/telemetry")
        .json(json!({ "platform": "ios", "version": "1.7.0.1", "native": 2 }))
        .await
        .assert_status(422);

    app.post("/v1/apps/roleta/telemetry")
        .json(json!({ "platform": "ios", "version": "1.7.0", "native": 2147483648u32 }))
        .await
        .assert_status(422);

    app.assert_database_count("adoptions", 0).await;

    Ok(())
}

#[laravel::test]
async fn telemetry_keeps_counting_after_a_release_is_rolled_back(app: Application) -> laravel::Result<()> {
    seed_app().await?;
    let release = Release::query()
        .filter(Release::version.eq("1.7.0"))
        .first()
        .await?
        .expect("seeded release");
    release.delete().await?;

    app.post("/v1/apps/roleta/telemetry")
        .json(ping("1.7.0"))
        .await
        .assert_no_content();

    app.assert_database_count("adoptions", 1).await;

    Ok(())
}
