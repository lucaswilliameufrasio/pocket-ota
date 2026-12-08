use app::support::auth;
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test]
async fn options_report_what_is_configured(app: Application) {
    app.get("/v1/auth/options")
        .await
        .assert_ok()
        .assert_json(json!({
            "token": true,
            "magic": true,
            "social": [],
            "muira": false,
        }));
}

#[laravel::test]
async fn a_magic_request_is_always_204_and_only_issues_for_an_allowed_email(
    app: Application,
) -> laravel::Result<()> {
    app.post("/v1/auth/magic")
        .json(json!({ "email": "test@example.com" }))
        .await
        .assert_no_content();
    app.assert_database_count("login_tokens", 1).await;

    app.post("/v1/auth/magic")
        .json(json!({ "email": "stranger@example.com" }))
        .await
        .assert_no_content();
    app.assert_database_count("login_tokens", 1).await;

    Ok(())
}

#[laravel::test]
async fn a_magic_token_creates_one_session_and_cannot_be_replayed(
    app: Application,
) -> laravel::Result<()> {
    let token = auth::create_magic_token("test@example.com", 15).await?;

    app.get(format!("/v1/auth/magic/{token}"))
        .await
        .assert_redirect();
    app.assert_database_count("admin_sessions", 1).await;

    app.get(format!("/v1/auth/magic/{token}"))
        .await
        .assert_redirect_to("http://admin.test#/acesso?erro=link");
    app.assert_database_count("admin_sessions", 1).await;

    Ok(())
}

#[laravel::test]
async fn a_session_token_authorizes_the_operator_surface_until_logout(
    app: Application,
) -> laravel::Result<()> {
    let token = auth::create_session("test@example.com", "magic", 60).await?;

    app.get("/v1/apps").token(&token).await.assert_ok();
    app.get("/v1/auth/me")
        .token(&token)
        .await
        .assert_ok()
        .assert_json(json!({ "mode": "session", "email": "test@example.com" }));

    app.post("/v1/auth/logout").token(&token).await.assert_no_content();

    app.get("/v1/apps").token(&token).await.assert_status(401);
    app.get("/v1/auth/me")
        .token("test-admin-token")
        .await
        .assert_json(json!({ "mode": "token" }));

    Ok(())
}

#[laravel::test]
async fn an_expired_session_is_refused(app: Application) -> laravel::Result<()> {
    let token = auth::create_session("test@example.com", "magic", 0).await?;

    app.get("/v1/apps").token(&token).await.assert_status(401);

    Ok(())
}
