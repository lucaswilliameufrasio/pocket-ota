use laravel::Application;

/// A throwaway key for every test run: 32 bytes of `0x2a`, base64. The tests
/// derive the public key from it, so nothing is hardcoded twice.
pub const TEST_SIGNING_KEY: &str = "KioqKioqKioqKioqKioqKioqKioqKioqKioqKioqKio=";
use laravel::foundation::ApplicationBuilder;

/// Create a fresh application for tests, reading `.env.testing` or `.env` with the overrides below.
pub fn create() -> Application {
    configure().create()
}

pub fn configure() -> ApplicationBuilder {
    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "true"),
            ("BCRYPT_ROUNDS", "4"),
            ("BROADCAST_CONNECTION", "discard"),
            ("CACHE_STORE", "memory"),
            ("FEATURE_STORE", "memory"),
            ("INERTIA_SSR", "false"),
            ("MAIL_MAILER", "log"),
            ("OTEL_SDK_DISABLED", "true"),
            ("OTA_ADMIN_TOKEN", "test-admin-token"),
            ("OTA_ARTIFACTS_BASE", "http://artifacts.test"),
            ("OTA_ARTIFACTS_PROBE", "http://artifacts.test"),
            ("OTA_SIGNING_KEY", TEST_SIGNING_KEY),
            ("OTA_SIGNING_KEY_ID", "k-test"),
            ("OTA_OPERATOR", "test-operator"),
            ("ADMIN_URL", "http://admin.test"),
            ("APP_URL", "http://api.test"),
            ("AUTH_ALLOWED_EMAILS", "test@example.com"),
            ("AUTH_MAGIC_ENABLED", "true"),
            ("AUTH_SESSION_MINUTES", "60"),
            ("AUTH_MAGIC_MINUTES", "15"),
            ("QUEUE_CONNECTION", "sync"),
            ("SEARCH_ENGINE", "database"),
            ("SESSION_DRIVER", "memory"),
            ("SMS_SENDER", "log"),
            ("WORKFLOW_STORE", "memory"),
        ])
        .refresh_database()
}
