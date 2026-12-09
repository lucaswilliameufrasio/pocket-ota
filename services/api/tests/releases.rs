use app::models::{AppEntry, StringList};
use laravel::model::create;
use laravel::http::client;
use laravel::testing::prelude::*;
use serde_json::json;

const TOKEN: &str = "test-admin-token";

#[laravel::test]
async fn the_operator_surface_needs_a_token(app: Application) {
    app.get("/v1/apps").await.assert_status(401);
    app.get("/v1/releases").await.assert_status(401);

    app.get("/v1/apps")
        .token(TOKEN)
        .await
        .assert_ok()
        .assert_json(json!({ "data": [] }));
}

#[laravel::test]
async fn apps_are_registered_once_and_a_duplicate_slug_is_rejected(app: Application) -> laravel::Result<()> {
    app.post("/v1/apps")
        .token(TOKEN)
        .json(json!({
            "slug": "roleta",
            "name": "Roleta de Bar",
            "platforms": ["ios", "android"],
            "channels": ["stable", "beta"],
        }))
        .await
        .assert_created()
        .assert_json(json!({
            "data": {
                "slug": "roleta",
                "name": "Roleta de Bar",
                "platforms": ["ios", "android"],
                "channels": ["stable", "beta"],
            }
        }));

    let response = app
        .post("/v1/apps")
        .token(TOKEN)
        .json(json!({
            "slug": "roleta",
            "name": "Outra",
            "platforms": ["ios"],
            "channels": ["stable"],
        }))
        .await;

    response.assert_status(422);
    assert!(
        response.json()["errors"]["slug"]
            .as_array()
            .is_some_and(|messages| !messages.is_empty())
    );

    Ok(())
}

#[laravel::test]
async fn a_release_whose_artifact_is_not_uploaded_is_refused(app: Application) -> laravel::Result<()> {
    seed_app().await?;
    let http = client::fake().with("artifacts.test/*", 404);

    let response = app
        .post("/v1/releases")
        .token(TOKEN)
        .json(release_body("1.2.0"))
        .await;

    response.assert_status(422);
    assert_eq!(
        response.json()["message"],
        "Artifact not found in the artifact service. Upload it first."
    );

    http.assert_sent(|request| request.url().contains("/artifacts/"));

    Ok(())
}

#[laravel::test]
async fn publishing_an_unknown_app_reports_the_field(app: Application) -> laravel::Result<()> {
    let http = client::fake().with("artifacts.test/*", 200);

    let response = app
        .post("/v1/releases")
        .token(TOKEN)
        .json(release_body("1.2.0"))
        .await;

    response.assert_status(422);
    assert!(
        response.json()["errors"]["app"]
            .as_array()
            .is_some_and(|messages| !messages.is_empty())
    );

    let _ = &http;

    Ok(())
}

#[laravel::test]
async fn publishing_a_release_whose_platform_is_not_declared_is_refused(app: Application) -> laravel::Result<()> {
    seed_app().await?;
    let http = client::fake().with("artifacts.test/*", 200);

    let mut body = release_body("1.2.0");
    body["platform"] = json!("android");

    let response = app.post("/v1/releases").token(TOKEN).json(body).await;

    response.assert_status(422);
    assert!(
        response.json()["errors"]["platform"]
            .as_array()
            .is_some_and(|messages| !messages.is_empty())
    );
    let _ = &http;

    Ok(())
}

#[laravel::test]
async fn publishing_republishing_and_removing_a_release_moves_the_manifest(app: Application) -> laravel::Result<()> {
    seed_app().await?;
    let http = client::fake().with("artifacts.test/*", 200);

    let created = app
        .post("/v1/releases")
        .token(TOKEN)
        .json(release_body("1.2.0"))
        .await;
    created.assert_created();
    let id = created.json()["data"]["id"].as_u64().unwrap();
    assert_eq!(created.json()["data"]["publishedBy"], "test-operator");

    app.get("/v1/apps/roleta/manifest/ios?channel=stable&native=7&version=1.1.0")
        .await
        .assert_ok()
        .assert_json(json!({ "version": "1.2.0" }));

    // Republishing the same version updates the row instead of duplicating it.
    app.post("/v1/releases")
        .token(TOKEN)
        .json(release_body("1.2.0"))
        .await
        .assert_created();
    app.assert_database_count("releases", 1).await;
    app.assert_database_count("published_versions", 1).await;

    app.delete(format!("/v1/releases/{id}"))
        .token(TOKEN)
        .await
        .assert_ok();

    // Deleting the release is the rollback: the manifest stops offering it, but
    // the version stays recorded so devices still running it keep reporting.
    app.assert_database_count("published_versions", 1).await;
    app.get("/v1/apps/roleta/manifest/ios?channel=stable&native=7&version=1.1.0")
        .await
        .assert_no_content();

    let _ = &http;

    Ok(())
}

async fn seed_app() -> laravel::Result<()> {
    create!(AppEntry {
        slug: "roleta",
        name: "Roleta de Bar",
        platforms: StringList(vec!["ios".into()]),
        channels: StringList(vec!["stable".into()]),
    })
    .await?;

    Ok(())
}

fn release_body(version: &str) -> serde_json::Value {
    json!({
        "app": "roleta",
        "platform": "ios",
        "channel": "stable",
        "version": version,
        "minNative": 7,
        "sha256": "ab".repeat(32),
        "size": 8888,
        "notes": "corrige o giro travado",
        "mandatory": false,
    })
}
