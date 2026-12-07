use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::SigningKey;
use laravel::console::{Console, command};

/// Generate the Ed25519 keypair the manifest is signed with.
///
/// Prints the secret for `OTA_SIGNING_KEY` and the public key the app pins.
/// Keeping it here means nobody has to reach for another language's crypto
/// library to rotate a key.
#[command("ota:key")]
pub async fn generate_key(console: &mut Console) -> laravel::Result<()> {
    let mut seed = [0u8; 32];
    if getrandom::fill(&mut seed).is_err() {
        console.error("não foi possível ler entropia do sistema");

        return Ok(());
    }

    let signing = SigningKey::from_bytes(&seed);

    console.line(String::new());
    console.line(format!("OTA_SIGNING_KEY={}", STANDARD.encode(signing.to_bytes())));
    console.line("OTA_SIGNING_KEY_ID=k1");
    console.line(String::new());
    console.line(format!(
        "chave pública (fixar no app): {}",
        STANDARD.encode(signing.verifying_key().to_bytes())
    ));

    Ok(())
}
