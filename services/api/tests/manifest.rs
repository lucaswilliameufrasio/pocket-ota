use app::models::{AppEntry, Release, StringList};
use app::testing::TEST_SIGNING_KEY;
use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signature, SigningKey, VerifyingKey};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

async fn seed_roleta() -> laravel::Result<()> {
    create!(AppEntry {
        slug: "roleta",
        name: "Roleta de Bar",
        platforms: StringList(vec!["ios".into(), "android".into()]),
        channels: StringList(vec!["stable".into()]),
    })
    .await?;

    create!(Release {
        app: "roleta",
        platform: "ios",
        channel: "stable",
        version: "1.2.0",
        min_native: 7,
        sha256: "ab".repeat(32),
        size: 8888,
        mandatory: false,
        notes: Some("corrige o giro travado".to_string()),
        published_at: laravel::now(),
    })
    .await?;

    Ok(())
}

fn verifying_key() -> VerifyingKey {
    let seed: [u8; 32] = STANDARD
        .decode(TEST_SIGNING_KEY)
        .unwrap()
        .as_slice()
        .try_into()
        .unwrap();

    SigningKey::from_bytes(&seed).verifying_key()
}

/// Rebuild the signed payload from the response alone, the way an independent
/// client does. If the server changes the layout, this stops verifying.
fn payload_from(body: &Value) -> String {
    let notes_hash = hex::encode(Sha256::digest(
        body["notes"].as_str().unwrap().as_bytes(),
    ));

    format!(
        "pocket-ota/1\napp={}\nplatform={}\nchannel={}\nversion={}\nsha256={}\nsize={}\nminNative={}\nmandatory={}\nnotes={}\npublishedAt={}\n",
        body["app"].as_str().unwrap(),
        body["platform"].as_str().unwrap(),
        body["channel"].as_str().unwrap(),
        body["version"].as_str().unwrap(),
        body["sha256"].as_str().unwrap(),
        body["size"].as_u64().unwrap(),
        body["minNative"].as_u64().unwrap(),
        u8::from(body["mandatory"].as_bool().unwrap()),
        notes_hash,
        body["publishedAt"].as_str().unwrap(),
    )
}

fn signature_of(body: &Value) -> Signature {
    let raw = STANDARD
        .decode(body["signature"]["value"].as_str().unwrap())
        .unwrap();

    Signature::from_slice(&raw).unwrap()
}

#[laravel::test]
async fn the_manifest_is_signed_over_its_identity_fields(app: Application) -> laravel::Result<()> {
    seed_roleta().await?;

    let response = app
        .get("/v1/apps/roleta/manifest/ios?channel=stable&native=7&version=1.1.0")
        .await;

    response.assert_ok();
    let body = response.json();

    assert_eq!(body["app"], "roleta");
    assert_eq!(body["platform"], "ios");
    assert_eq!(body["channel"], "stable");
    assert_eq!(body["version"], "1.2.0");
    assert_eq!(body["sha256"], "ab".repeat(32));
    assert_eq!(body["size"], 8888);
    assert_eq!(body["minNative"], 7);
    assert_eq!(body["mandatory"], false);
    assert_eq!(body["notes"], "corrige o giro travado");
    assert_eq!(body["signature"]["kid"], "k-test");
    assert_eq!(body["signature"]["alg"], "ed25519");
    assert_eq!(
        body["url"],
        format!(
            "http://artifacts.test/artifacts/{}",
            "ab".repeat(32)
        )
    );

    verifying_key()
        .verify_strict(payload_from(&body).as_bytes(), &signature_of(&body))
        .expect("manifest signature does not verify");

    Ok(())
}

#[laravel::test]
async fn tampering_with_a_signed_field_breaks_the_signature(app: Application) -> laravel::Result<()> {
    seed_roleta().await?;

    let mut body = app
        .get("/v1/apps/roleta/manifest/ios?channel=stable&native=7&version=1.1.0")
        .await
        .json();
    body["sha256"] = json!("cd".repeat(32));

    assert!(
        verifying_key()
            .verify_strict(payload_from(&body).as_bytes(), &signature_of(&body))
            .is_err()
    );

    Ok(())
}

#[laravel::test]
async fn an_up_to_date_client_gets_204_without_a_body(app: Application) -> laravel::Result<()> {
    seed_roleta().await?;

    app.get("/v1/apps/roleta/manifest/ios?channel=stable&native=7&version=1.2.0")
        .await
        .assert_no_content();

    Ok(())
}

#[laravel::test]
async fn a_native_gate_hides_updates_that_need_a_newer_binary(app: Application) -> laravel::Result<()> {
    seed_roleta().await?;

    app.get("/v1/apps/roleta/manifest/ios?channel=stable&native=6&version=1.0.0")
        .await
        .assert_no_content();

    Ok(())
}

#[laravel::test]
async fn an_unknown_app_is_404_and_an_undeclared_channel_is_422(app: Application) -> laravel::Result<()> {
    seed_roleta().await?;

    app.get("/v1/apps/nope/manifest/ios?native=7&version=0.0.0")
        .await
        .assert_status(404);

    app.get("/v1/apps/roleta/manifest/ios?channel=beta&native=7&version=0.0.0")
        .await
        .assert_status(422)
        .assert_json(json!({ "channels": ["stable"] }));

    Ok(())
}

#[laravel::test]
async fn the_public_key_endpoint_matches_the_signing_key(app: Application) -> laravel::Result<()> {
    app.get("/v1/signing-key")
        .await
        .assert_ok()
        .assert_json(json!({
            "kid": "k-test",
            "alg": "ed25519",
            "publicKey": STANDARD.encode(verifying_key().to_bytes()),
        }));

    Ok(())
}
