use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signer as _, SigningKey};
use sha2::{Digest, Sha256};

/// Algorithm name carried in the manifest. Rotation to ML-DSA replaces this
/// string and the verifier, not the manifest layout.
pub const ALGORITHM: &str = "ed25519";

/// Versioned prefix of the signed payload, so a future format starts at `2`.
pub const PAYLOAD_VERSION: &str = "pocket-ota/1";

/// What the signature covers.
///
/// The artifact URL is deliberately absent: it may point at a CDN whose host
/// changes, while the bytes stay pinned by `sha256`.
pub struct Manifest<'a> {
    pub app: &'a str,
    pub platform: &'a str,
    pub channel: &'a str,
    pub version: &'a str,
    pub sha256: &'a str,
    pub size: u64,
    pub min_native: u32,
    pub mandatory: bool,
    pub notes: &'a str,
    pub published_at: &'a str,
}

impl Manifest<'_> {
    /// Line-based on purpose: free text enters as its SHA-256, so no escaping
    /// rule has to match between Rust, PHP, Swift and TypeScript.
    pub fn payload(&self) -> String {
        let notes = hex::encode(Sha256::digest(self.notes.as_bytes()));

        format!(
            "{PAYLOAD_VERSION}\napp={app}\nplatform={platform}\nchannel={channel}\nversion={version}\nsha256={sha256}\nsize={size}\nminNative={min_native}\nmandatory={mandatory}\nnotes={notes}\npublishedAt={published_at}\n",
            published_at = self.published_at,
            app = self.app,
            platform = self.platform,
            channel = self.channel,
            version = self.version,
            sha256 = self.sha256,
            size = self.size,
            min_native = self.min_native,
            mandatory = u8::from(self.mandatory),
        )
    }
}

pub struct Signer {
    key: SigningKey,
    kid: String,
}

impl Signer {
    /// Accepts a base64 32-byte seed or a base64 64-byte libsodium secret key.
    /// An empty key means the deployment is not configured, which is not a
    /// startup failure: the manifest endpoint answers 503 instead of silently
    /// serving something no updated client would accept.
    pub fn from_config(secret: &str, kid: &str) -> Result<Option<Self>, String> {
        if secret.is_empty() {
            return Ok(None);
        }

        let decoded = STANDARD
            .decode(secret)
            .map_err(|_| "OTA_SIGNING_KEY must be base64".to_string())?;

        let seed: [u8; 32] = match decoded.len() {
            32 => decoded.as_slice().try_into().expect("length checked"),
            64 => decoded[..32].try_into().expect("length checked"),
            _ => return Err("OTA_SIGNING_KEY must decode to 32 or 64 bytes".into()),
        };

        Ok(Some(Self {
            key: SigningKey::from_bytes(&seed),
            kid: kid.to_string(),
        }))
    }

    pub fn kid(&self) -> &str {
        &self.kid
    }

    pub fn public_key(&self) -> String {
        STANDARD.encode(self.key.verifying_key().to_bytes())
    }

    pub fn sign(&self, payload: &str) -> String {
        STANDARD.encode(self.key.sign(payload.as_bytes()).to_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest<'a>(notes: &'a str) -> Manifest<'a> {
        Manifest {
            app: "roleta",
            platform: "ios",
            channel: "stable",
            version: "1.2.0",
            sha256: "abababababababababababababababababababababababababababababababab",
            size: 8888,
            min_native: 7,
            mandatory: false,
            notes,
            published_at: "2026-12-07T10:00:00Z",
        }
    }

    #[test]
    fn payload_matches_the_documented_layout() {
        assert_eq!(
            manifest("corrige o giro travado").payload(),
            concat!(
                "pocket-ota/1\n",
                "app=roleta\n",
                "platform=ios\n",
                "channel=stable\n",
                "version=1.2.0\n",
                "sha256=abababababababababababababababababababababababababababababababab\n",
                "size=8888\n",
                "minNative=7\n",
                "mandatory=0\n",
                "notes=2c9c26636a68bd7bc4eb337ce5397a91b11bc9fad14722c666517000b7b9335c\n",
                "publishedAt=2026-12-07T10:00:00Z\n",
            ),
        );
    }

    #[test]
    fn a_seed_and_a_sodium_secret_key_produce_the_same_signature() {
        let seed = STANDARD.encode([7u8; 32]);
        let mut sodium = [0u8; 64];
        sodium[..32].copy_from_slice(&[7u8; 32]);
        let sodium_key = STANDARD.encode(sodium);

        let from_seed = Signer::from_config(&seed, "k1").unwrap().unwrap();
        let from_sodium = Signer::from_config(&sodium_key, "k1").unwrap().unwrap();

        assert_eq!(from_seed.public_key(), from_sodium.public_key());
        assert_eq!(
            from_seed.sign(&manifest("nota").payload()),
            from_sodium.sign(&manifest("nota").payload()),
        );
    }

    #[test]
    fn an_empty_key_is_not_a_signer_and_a_bad_key_is_an_error() {
        assert!(Signer::from_config("", "k1").unwrap().is_none());
        assert!(Signer::from_config("not base64!!", "k1").is_err());
        assert!(Signer::from_config(&STANDARD.encode([1u8; 31]), "k1").is_err());
    }
}
