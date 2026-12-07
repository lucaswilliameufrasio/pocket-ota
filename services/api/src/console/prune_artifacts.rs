use laravel::config::Section;
use laravel::console::{Console, command};
use laravel::http::client;
use laravel::time::Timestamp;
use serde::Deserialize;

use crate::config::ota::Ota;
use crate::models::Release;

#[derive(Deserialize)]
struct Artifact {
    sha256: String,
    size: u64,
    last_modified: String,
}

/// Delete bundles no release points at any more.
///
/// Deleting a release is the rollback mechanism, so its artifact must survive
/// a grace period: an operator who rolls back and re-publishes should not have
/// to upload again. Referenced bundles are never touched, whatever their age.
#[command("ota:gc")]
pub async fn prune_artifacts(
    /// Keep unreferenced artifacts younger than this, in days.
    #[arg(long, default_value_t = 30)]
    days: i64,
    /// Delete instead of only reporting.
    #[arg(long)]
    apply: bool,
    ota: Section<Ota>,
    console: &mut Console,
) -> laravel::Result<()> {
    let token = ota.artifact_token();
    if token.is_empty() {
        console.error("OTA_ARTIFACTS_TOKEN/OTA_ADMIN_TOKEN vazio: o artifactd recusa listar e apagar.");

        return Ok(());
    }

    let url = format!("{}/artifacts", ota.probe_base().trim_end_matches('/'));
    let artifacts: Vec<Artifact> = client::get(&url).token(token).send().await?.json()?;

    let releases = Release::query().get().await?;
    let referenced: std::collections::HashSet<&str> =
        releases.iter().map(|release| release.sha256.as_str()).collect();

    let now = laravel::now().timestamp().as_second();
    let mut kept = 0;
    let mut pending = 0;
    let mut deleted = 0;

    for artifact in &artifacts {
        if referenced.contains(artifact.sha256.as_str()) {
            kept += 1;

            continue;
        }

        let modified: Timestamp = match artifact.last_modified.parse() {
            Ok(value) => value,
            Err(_) => {
                console.warn(format!(
                    "  ignorado {}  data inválida ({})",
                    short(&artifact.sha256),
                    artifact.last_modified
                ));

                continue;
            }
        };
        let age_days = (now - modified.as_second()) / 86_400;

        if age_days < days {
            pending += 1;
            console.info(format!(
                "  mantido  {}  {} B  {age_days}d  (dentro da carência)",
                short(&artifact.sha256),
                artifact.size
            ));

            continue;
        }

        if !apply {
            console.info(format!(
                "  apagaria {}  {} B  {age_days}d",
                short(&artifact.sha256),
                artifact.size
            ));
            deleted += 1;

            continue;
        }

        let delete = format!(
            "{}/artifacts/{}",
            ota.probe_base().trim_end_matches('/'),
            artifact.sha256
        );
        let response = client::delete(&delete).token(token).send().await?;

        if response.status().is_success() {
            console.success(format!(
                "  apagado  {}  {} B  {age_days}d",
                short(&artifact.sha256),
                artifact.size
            ));
            deleted += 1;
        } else {
            console.warn(format!(
                "  falhou   {}  HTTP {}",
                short(&artifact.sha256),
                response.status()
            ));
        }
    }

    console.line(format!(
        "{} artefato(s): {} referenciado(s), {} órfão(s) na carência, {} {}.",
        artifacts.len(),
        kept,
        pending,
        deleted,
        if apply { "apagado(s)" } else { "a apagar" }
    ));

    if !apply && deleted > 0 {
        console.line("Dry-run: rode com --apply para apagar.");
    }

    Ok(())
}

fn short(sha256: &str) -> &str {
    sha256.get(..12).unwrap_or(sha256)
}
