use laravel::config::Section;

#[derive(Clone, Section)]
pub struct Ota {
    /// Bearer token for the operator surface.
    #[env("OTA_ADMIN_TOKEN", default = "")]
    pub admin_token: String,

    /// Public base URL that devices download bundles from.
    #[env("OTA_ARTIFACTS_BASE", default = "http://localhost:8090")]
    pub artifacts_base: String,

    /// Where this API reaches the artifact service (differs behind Docker/CDN).
    #[env("OTA_ARTIFACTS_PROBE")]
    pub artifacts_probe: Option<String>,

    /// Token for upload/list/delete on the artifact service. Falls back to the
    /// admin token when unset, so one secret covers the operator surface.
    #[env("OTA_ARTIFACTS_TOKEN")]
    pub artifacts_token: Option<String>,

    /// Ed25519 secret key, base64: a 32-byte seed or a 64-byte libsodium key.
    #[env("OTA_SIGNING_KEY", default = "")]
    pub signing_key: String,

    /// Travels in the manifest so the app can rotate keys without a redesign.
    #[env("OTA_SIGNING_KEY_ID", default = "k1")]
    pub signing_key_id: String,

    /// Label recorded on apps and releases. It names the operator, it does not
    /// authenticate them: the bearer token is still the only credential.
    #[env("OTA_OPERATOR", default = "operator")]
    pub operator: String,
}

impl Ota {
    pub fn probe_base(&self) -> &str {
        self.artifacts_probe
            .as_deref()
            .filter(|value| !value.is_empty())
            .unwrap_or(&self.artifacts_base)
    }

    pub fn artifact_token(&self) -> &str {
        self.artifacts_token
            .as_deref()
            .filter(|value| !value.is_empty())
            .unwrap_or(&self.admin_token)
    }

    pub fn artifact_url(&self, sha256: &str) -> String {
        format!("{}/artifacts/{sha256}", self.artifacts_base.trim_end_matches('/'))
    }
}
