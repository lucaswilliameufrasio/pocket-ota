use laravel::config::Section;

#[derive(Clone, Section)]
pub struct AdminAuth {
    /// Where the admin SPA lives; the login flows redirect back here.
    #[env("ADMIN_URL", default = "http://localhost:5173")]
    pub admin_url: String,

    /// Public base of this API, used to build the magic link.
    #[env("APP_URL", default = "http://localhost:8080")]
    pub public_url: String,

    /// Comma-separated allowlist. Empty disables magic link and social login:
    /// an open admin is worse than no admin.
    #[env("AUTH_ALLOWED_EMAILS", separator = ",")]
    pub allowed_emails: Vec<String>,

    /// Magic link is opt-in, and only when an email transport is configured.
    #[env("AUTH_MAGIC_ENABLED", default = "false")]
    pub magic_enabled: String,

    /// Session lifetime, in minutes.
    #[env("AUTH_SESSION_MINUTES", default = 720)]
    pub session_minutes: i64,

    /// Magic link lifetime, in minutes.
    #[env("AUTH_MAGIC_MINUTES", default = 15)]
    pub magic_minutes: i64,

    /// Muira (OIDC). Enabled only when the client is configured.
    #[env("MUIRA_ISSUER")]
    pub muira_issuer: Option<String>,
    #[env("MUIRA_CLIENT_ID")]
    pub muira_client_id: Option<String>,
    #[env("MUIRA_CLIENT_SECRET")]
    pub muira_client_secret: Option<String>,
    #[env("MUIRA_REDIRECT_URI")]
    pub muira_redirect_uri: Option<String>,

    /// Laravel's social login reads the client id/secret itself; these are only
    /// used to tell the panel which buttons exist.
    #[env("GOOGLE_CLIENT_ID")]
    pub google_client_id: Option<String>,
    #[env("GITHUB_CLIENT_ID")]
    pub github_client_id: Option<String>,
}

impl AdminAuth {
    pub fn magic_enabled(&self) -> bool {
        self.magic_enabled.eq_ignore_ascii_case("true")
    }

    pub fn muira_configured(&self) -> bool {
        self.muira_issuer.is_some()
            && self.muira_client_id.as_deref().is_some_and(|v| !v.is_empty())
            && self.muira_client_secret.as_deref().is_some_and(|v| !v.is_empty())
    }

    pub fn social_providers(&self) -> Vec<&'static str> {
        let mut providers = Vec::new();
        if self.google_client_id.as_deref().is_some_and(|v| !v.is_empty()) {
            providers.push("google");
        }
        if self.github_client_id.as_deref().is_some_and(|v| !v.is_empty()) {
            providers.push("github");
        }
        providers
    }

    pub fn allows(&self, email: &str) -> bool {
        let email = email.trim().to_ascii_lowercase();
        self.allowed_emails
            .iter()
            .any(|allowed| allowed.trim().eq_ignore_ascii_case(&email))
    }
}
