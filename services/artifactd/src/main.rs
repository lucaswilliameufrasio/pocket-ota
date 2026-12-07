use std::{net::SocketAddr, sync::Arc};

use aws_sdk_s3::{
    Client,
    error::{ProvideErrorMetadata, SdkError},
    primitives::ByteStream,
};
use axum::{
    Json, Router,
    extract::{Multipart, Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use bytes::Bytes;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tracing::{info, warn};

struct App {
    s3: Client,
    bucket: String,
    /// Bearer token for the write/read-admin surface. Empty disables it.
    admin_token: String,
}

#[derive(Debug)]
enum ApiError {
    BadRequest(String),
    Unauthorized(String),
    NotFound(String),
    Upstream(String),
    /// The stored object does not hash to the name it is stored under.
    Corruption(String),
    /// The service is misconfigured (no token), so writes must not be served.
    Unavailable(String),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            ApiError::BadRequest(message) => (StatusCode::BAD_REQUEST, message),
            ApiError::Unauthorized(message) => (StatusCode::UNAUTHORIZED, message),
            ApiError::NotFound(message) => (StatusCode::NOT_FOUND, message),
            ApiError::Upstream(message) => (StatusCode::BAD_GATEWAY, message),
            ApiError::Corruption(message) => (StatusCode::BAD_GATEWAY, message),
            ApiError::Unavailable(message) => (StatusCode::SERVICE_UNAVAILABLE, message),
        };
        (status, Json(serde_json::json!({ "error": message }))).into_response()
    }
}

#[derive(Serialize)]
struct Stored {
    sha256: String,
    size: usize,
    key: String,
}

#[derive(Serialize)]
struct Listed {
    sha256: String,
    size: i64,
    last_modified: String,
}

async fn health() -> &'static str {
    "ok"
}

async fn upload(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Result<Json<Stored>, ApiError> {
    authorize(&app, &headers)?;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|error| ApiError::BadRequest(error.to_string()))?
    {
        if field.name() != Some("file") {
            continue;
        }
        let data = field
            .bytes()
            .await
            .map_err(|error| ApiError::BadRequest(error.to_string()))?;
        if data.is_empty() {
            return Err(ApiError::BadRequest("empty artifact".into()));
        }

        let mut hasher = Sha256::new();
        hasher.update(&data);
        let sha256 = hex::encode(hasher.finalize());
        let key = format!("bundles/{sha256}.hbc");

        app.s3
            .put_object()
            .bucket(&app.bucket)
            .key(&key)
            .content_type("application/octet-stream")
            .cache_control("public, max-age=31536000, immutable")
            .body(ByteStream::from(data.clone()))
            .send()
            .await
            .map_err(|error| ApiError::Upstream(error.to_string()))?;

        info!(sha256 = %sha256, size = data.len(), "artifact stored");
        return Ok(Json(Stored {
            sha256,
            size: data.len(),
            key,
        }));
    }

    Err(ApiError::BadRequest("missing 'file' field".into()))
}

async fn download(
    State(app): State<Arc<App>>,
    Path(sha256): Path<String>,
) -> Result<Response, ApiError> {
    let key = artifact_key(&sha256)?;
    let object = app
        .s3
        .get_object()
        .bucket(&app.bucket)
        .key(&key)
        .send()
        .await
        .map_err(|error| {
            if is_not_found(&error) {
                ApiError::NotFound("no such artifact".into())
            } else {
                ApiError::Upstream(error.to_string())
            }
        })?;
    let body: Bytes = object
        .body
        .collect()
        .await
        .map_err(|error| ApiError::Upstream(error.to_string()))?
        .into_bytes();

    // The object is content-addressed, so the name *is* the check. Recomputing
    // it on read catches a truncated or rewritten object before it reaches a
    // device, instead of relying on the client to notice a digest mismatch it
    // can only report after downloading the whole thing.
    let mut hasher = Sha256::new();
    hasher.update(&body);
    let actual = hex::encode(hasher.finalize());
    if actual != sha256 {
        warn!(expected = %sha256, actual = %actual, "stored artifact does not match its key");
        return Err(ApiError::Corruption(
            "stored artifact does not match its content hash".into(),
        ));
    }

    Ok((
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream")),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=31536000, immutable"),
            ),
        ],
        body,
    )
        .into_response())
}

/// Admin listing: what is stored, oldest first, so the GC can reason about age.
async fn list(State(app): State<Arc<App>>, headers: HeaderMap) -> Result<Json<Vec<Listed>>, ApiError> {
    authorize(&app, &headers)?;

    let mut items = Vec::new();
    let mut continuation: Option<String> = None;
    loop {
        let mut request = app
            .s3
            .list_objects_v2()
            .bucket(&app.bucket)
            .prefix("bundles/");
        if let Some(token) = &continuation {
            request = request.continuation_token(token);
        }
        let page = request
            .send()
            .await
            .map_err(|error| ApiError::Upstream(error.to_string()))?;

        for object in page.contents() {
            let Some(key) = object.key() else { continue };
            let Some(sha256) = key
                .strip_prefix("bundles/")
                .and_then(|name| name.strip_suffix(".hbc"))
            else {
                continue;
            };
            items.push(Listed {
                sha256: sha256.to_string(),
                size: object.size().unwrap_or_default(),
                last_modified: object
                    .last_modified()
                    .map(|value| value.to_string())
                    .unwrap_or_default(),
            });
        }

        if page.is_truncated() == Some(true) {
            continuation = page.next_continuation_token().map(|value| value.to_string());
            if continuation.is_none() {
                break;
            }
        } else {
            break;
        }
    }

    items.sort_by(|left, right| left.last_modified.cmp(&right.last_modified));
    Ok(Json(items))
}

async fn delete(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(sha256): Path<String>,
) -> Result<StatusCode, ApiError> {
    authorize(&app, &headers)?;
    let key = artifact_key(&sha256)?;

    if let Err(error) = app
        .s3
        .head_object()
        .bucket(&app.bucket)
        .key(&key)
        .send()
        .await
    {
        return Err(if is_not_found(&error) {
            ApiError::NotFound("no such artifact".into())
        } else {
            ApiError::Upstream(error.to_string())
        });
    }

    app.s3
        .delete_object()
        .bucket(&app.bucket)
        .key(&key)
        .send()
        .await
        .map_err(|error| ApiError::Upstream(error.to_string()))?;

    info!(sha256 = %sha256, "artifact deleted");
    Ok(StatusCode::NO_CONTENT)
}

/// A missing object is a 404, not an upstream failure: the client asks for a
/// digest that may legitimately not exist (an old release pruned by the GC).
fn is_not_found<E, R>(error: &SdkError<E, R>) -> bool
where
    E: ProvideErrorMetadata,
{
    matches!(
        error.as_service_error().and_then(|inner| inner.code()),
        Some("NoSuchKey" | "NotFound" | "404")
    )
}

fn artifact_key(sha256: &str) -> Result<String, ApiError> {
    if sha256.len() != 64 || !sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(ApiError::BadRequest("sha256 must be 64 hex chars".into()));
    }
    Ok(format!("bundles/{sha256}.hbc"))
}

fn authorize(app: &App, headers: &HeaderMap) -> Result<(), ApiError> {
    // Fail closed: an instance without a token would accept anonymous uploads
    // and deletes over whatever network it is exposed to.
    if app.admin_token.is_empty() {
        return Err(ApiError::Unavailable(
            "ARTIFACTS_TOKEN is not configured; writes are refused".into(),
        ));
    }

    let presented = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .unwrap_or("");

    if constant_time_eq(presented.as_bytes(), app.admin_token.as_bytes()) {
        Ok(())
    } else {
        Err(ApiError::Unauthorized("invalid bearer token".into()))
    }
}

/// Compare without an early return, so a token cannot be guessed byte by byte
/// from response timing. Not a substitute for TLS, just one less oracle.
fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    // An empty configured token is "no token", never a match.
    if left.is_empty() || left.len() != right.len() {
        return false;
    }
    let mut difference = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        difference |= a ^ b;
    }
    difference == 0
}

async fn ensure_bucket(client: &Client, bucket: &str) {
    match client.create_bucket().bucket(bucket).send().await {
        Ok(_) => info!(bucket, "bucket created"),
        Err(error) => info!(bucket, reason = %error, "bucket already there or refused"),
    }
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "artifactd=info".into()),
        )
        .init();

    let bucket = std::env::var("BUCKET").unwrap_or_else(|_| "pocket-ota".into());
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(8090);
    let admin_token = std::env::var("ARTIFACTS_TOKEN").unwrap_or_default();
    if admin_token.is_empty() {
        warn!("ARTIFACTS_TOKEN is empty: uploads, listings and deletes are refused");
    }

    let config = aws_config::load_defaults(aws_config::BehaviorVersion::latest()).await;
    // Path-style addressing: the local emulator (and any S3-compatible host
    // without wildcard DNS) is reached at <endpoint>/<bucket>/<key>, not
    // <bucket>.<endpoint>/<key>.
    let s3 = Client::from_conf(
        aws_sdk_s3::config::Builder::from(&config)
            .force_path_style(true)
            .build(),
    );
    ensure_bucket(&s3, &bucket).await;

    let app = Arc::new(App {
        s3,
        bucket: bucket.clone(),
        admin_token,
    });

    let router = Router::new()
        .route("/health", get(health))
        .route("/artifacts", post(upload).get(list))
        .route("/artifacts/{sha256}", get(download).delete(delete))
        .with_state(app)
        .layer(tower_http::cors::CorsLayer::permissive());

    let address = SocketAddr::from(([0, 0, 0, 0], port));
    let listener = tokio::net::TcpListener::bind(address).await.expect("bind");
    info!(%address, bucket, "artifactd listening");
    axum::serve(listener, router).await.expect("serve");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_path_must_be_a_64_char_digest() {
        assert!(artifact_key(&"ab".repeat(32)).is_ok());
        assert!(artifact_key("../etc/passwd").is_err());
        assert!(artifact_key(&"ab".repeat(31)).is_err());
        assert!(artifact_key(&"zz".repeat(32)).is_err());
    }

    #[test]
    fn token_comparison_rejects_every_difference() {
        assert!(constant_time_eq(b"dev-admin-token", b"dev-admin-token"));
        assert!(!constant_time_eq(b"dev-admin-token", b"dev-admin-tokeN"));
        assert!(!constant_time_eq(b"dev-admin-token", b"dev-admin-tokens"));
        assert!(!constant_time_eq(b"", b""));
    }
}
