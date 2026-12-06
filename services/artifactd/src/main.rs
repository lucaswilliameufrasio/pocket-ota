use std::{net::SocketAddr, sync::Arc};

use aws_sdk_s3::{Client, primitives::ByteStream};
use axum::{
    Json, Router,
    extract::{Multipart, Path, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use bytes::Bytes;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tracing::info;

struct App {
    s3: Client,
    bucket: String,
}

#[derive(Debug)]
enum ApiError {
    BadRequest(String),
    Upstream(String),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            ApiError::BadRequest(message) => (StatusCode::BAD_REQUEST, message),
            ApiError::Upstream(message) => (StatusCode::BAD_GATEWAY, message),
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

async fn health() -> &'static str {
    "ok"
}

async fn upload(
    State(app): State<Arc<App>>,
    mut multipart: Multipart,
) -> Result<Json<Stored>, ApiError> {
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
    if !sha256.chars().all(|c| c.is_ascii_hexdigit()) || sha256.len() != 64 {
        return Err(ApiError::BadRequest("sha256 must be 64 hex chars".into()));
    }
    let key = format!("bundles/{sha256}.hbc");
    let object = app
        .s3
        .get_object()
        .bucket(&app.bucket)
        .key(&key)
        .send()
        .await
        .map_err(|error| ApiError::Upstream(error.to_string()))?;
    let body: Bytes = object
        .body
        .collect()
        .await
        .map_err(|error| ApiError::Upstream(error.to_string()))?
        .into_bytes();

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
    });

    let router = Router::new()
        .route("/health", get(health))
        .route("/artifacts", post(upload))
        .route("/artifacts/{sha256}", get(download))
        .with_state(app)
        .layer(tower_http::cors::CorsLayer::permissive());

    let address = SocketAddr::from(([0, 0, 0, 0], port));
    let listener = tokio::net::TcpListener::bind(address).await.expect("bind");
    info!(%address, bucket, "artifactd listening");
    axum::serve(listener, router).await.expect("serve");
}
