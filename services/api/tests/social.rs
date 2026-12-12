use laravel::auth::social::{self, Provider};
use laravel::testing::prelude::*;

#[laravel::test]
async fn google_login_with_an_allowed_email_creates_a_session(app: Application) {
    let social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-1").verified_email("test@example.com"),
    );

    app.get("/auth/google/redirect").await.assert_redirect();
    social.assert_redirected(Provider::GOOGLE);

    let response = app.get("/auth/google/callback").await;
    response.assert_redirect();
    assert!(
        response
            .header("location")
            .is_some_and(|value| value.contains("#/acesso?token="))
    );

    app.assert_database_count("admin_sessions", 1).await;
}

#[laravel::test]
async fn google_login_with_a_stranger_is_refused(app: Application) {
    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-2").verified_email("stranger@example.com"),
    );

    app.get("/auth/google/callback")
        .await
        .assert_redirect_to("http://admin.test#/acesso?erro=acesso");

    app.assert_database_count("admin_sessions", 0).await;
}

#[laravel::test]
async fn an_unverified_email_is_refused(app: Application) {
    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-3").unverified_email("test@example.com"),
    );

    app.get("/auth/google/callback")
        .await
        .assert_redirect_to("http://admin.test#/acesso?erro=email");

    app.assert_database_count("admin_sessions", 0).await;
}
