use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use p256::pkcs8::DecodePrivateKey;

pub const MAX_LIFETIME_SECS: u64 = 15_777_000;

#[derive(Debug, Clone, PartialEq)]
pub struct KeyConfig {
    pub team_id: String,
    pub key_id: String,
}

fn is_apple_id(value: &str) -> bool {
    value.len() == 10 && value.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

impl KeyConfig {
    pub fn new(team_id: &str, key_id: &str) -> Result<Self, String> {
        let (team_id, key_id) = (team_id.trim().to_ascii_uppercase(), key_id.trim().to_ascii_uppercase());
        if !is_apple_id(&team_id) {
            return Err("the Team ID is 10 letters and digits, shown under Membership on developer.apple.com".into());
        }
        if !is_apple_id(&key_id) {
            return Err("the Key ID is 10 letters and digits, shown next to your MusicKit key".into());
        }
        Ok(Self { team_id, key_id })
    }
}

pub fn parse_key(pem: &str) -> Result<SigningKey, String> {
    SigningKey::from_pkcs8_pem(pem.trim()).map_err(|_| {
        "that doesn't look like a MusicKit .p8 key; paste the whole file, including the BEGIN and END lines".into()
    })
}

pub fn developer_token(key: &SigningKey, config: &KeyConfig, issued_at: u64, lifetime_secs: u64) -> String {
    let lifetime = lifetime_secs.min(MAX_LIFETIME_SECS);
    let header = serde_json::json!({ "alg": "ES256", "kid": config.key_id, "typ": "JWT" });
    let claims = serde_json::json!({ "iss": config.team_id, "iat": issued_at, "exp": issued_at + lifetime });
    let signing_input = format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(header.to_string()),
        URL_SAFE_NO_PAD.encode(claims.to_string())
    );
    let signature: Signature = key.sign(signing_input.as_bytes());
    format!("{signing_input}.{}", URL_SAFE_NO_PAD.encode(signature.to_bytes()))
}

pub fn expiry(token: &str) -> Option<u64> {
    let payload = token.split('.').nth(1)?;
    let claims: serde_json::Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(payload).ok()?).ok()?;
    claims["exp"].as_u64()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use p256::ecdsa::VerifyingKey;
    use p256::ecdsa::signature::Verifier;
    use p256::pkcs8::{EncodePrivateKey, LineEnding};

    pub fn test_key_pem() -> String {
        let key = SigningKey::from_bytes(&[7u8; 32].into()).unwrap();
        key.to_pkcs8_pem(LineEnding::LF).unwrap().to_string()
    }

    fn decode(part: &str) -> serde_json::Value {
        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(part).unwrap()).unwrap()
    }

    #[test]
    fn validates_ids() {
        assert!(KeyConfig::new("ab12cd34ef", " 1234567890 ").is_ok());
        assert_eq!(KeyConfig::new("ab12cd34ef", "1234567890").unwrap().team_id, "AB12CD34EF");
        assert!(KeyConfig::new("SHORT", "1234567890").is_err());
        assert!(KeyConfig::new("AB12CD34EF", "12345-7890").is_err());
    }

    #[test]
    fn rejects_garbage_keys() {
        assert!(parse_key("not a key").is_err());
        assert!(parse_key("-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----").is_err());
        assert!(parse_key(&format!("\n  {}  \n", test_key_pem())).is_ok());
    }

    #[test]
    fn token_has_apple_shape_and_verifies() {
        let key = parse_key(&test_key_pem()).unwrap();
        let config = KeyConfig::new("AB12CD34EF", "KEY1234567").unwrap();
        let token = developer_token(&key, &config, 1_800_000_000, 99_999_999);
        let parts: Vec<&str> = token.split('.').collect();
        assert_eq!(parts.len(), 3);
        let header = decode(parts[0]);
        let claims = decode(parts[1]);
        assert_eq!(header["alg"], "ES256");
        assert_eq!(header["kid"], "KEY1234567");
        assert_eq!(claims["iss"], "AB12CD34EF");
        assert_eq!(claims["iat"], 1_800_000_000u64);
        assert_eq!(claims["exp"], 1_800_000_000u64 + MAX_LIFETIME_SECS);
        assert!(claims.get("origin").is_none());
        assert_eq!(expiry(&token), Some(1_800_000_000 + MAX_LIFETIME_SECS));
        assert_eq!(expiry("garbage"), None);
        let signature = Signature::from_slice(&URL_SAFE_NO_PAD.decode(parts[2]).unwrap()).unwrap();
        let verifying = VerifyingKey::from(&key);
        assert!(verifying.verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &signature).is_ok());
    }
}
