use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use ring::rand::{SecureRandom, SystemRandom};

use crate::error::{AppError, Result};

const PREFIX: &str = "enc:v1:";
const NONCE_LEN: usize = 12;
const KEY_LEN: usize = 32;
const KEY_FILE_NAME: &str = "workflow-secrets.key";

pub fn key_path(config_dir: &Path) -> PathBuf {
    config_dir.join(KEY_FILE_NAME)
}

pub fn is_encrypted(value: &str) -> bool {
    value.starts_with(PREFIX)
}

pub fn encrypt(plaintext: &str, key: &[u8; KEY_LEN]) -> Result<String> {
    let unbound = UnboundKey::new(&AES_256_GCM, key)
        .map_err(|_| AppError::InvalidInput("invalid workflow secret key".to_string()))?;
    let sealing_key = LessSafeKey::new(unbound);
    let rng = SystemRandom::new();
    let mut nonce_bytes = [0u8; NONCE_LEN];
    rng.fill(&mut nonce_bytes)
        .map_err(|_| AppError::InvalidInput("failed to generate nonce".to_string()))?;
    let nonce = Nonce::assume_unique_for_key(nonce_bytes);
    let mut in_out = plaintext.as_bytes().to_vec();
    sealing_key
        .seal_in_place_append_tag(nonce, Aad::empty(), &mut in_out)
        .map_err(|_| AppError::InvalidInput("failed to encrypt workflow secret".to_string()))?;
    let mut payload = Vec::with_capacity(NONCE_LEN + in_out.len());
    payload.extend_from_slice(&nonce_bytes);
    payload.extend_from_slice(&in_out);
    Ok(format!("{PREFIX}{}", hex_encode(&payload)))
}

pub fn decrypt(payload: &str, key: &[u8; KEY_LEN]) -> Result<String> {
    let body = payload
        .strip_prefix(PREFIX)
        .ok_or_else(|| AppError::InvalidInput("workflow secret is not encrypted".to_string()))?;
    let raw = hex_decode(body)?;
    if raw.len() <= NONCE_LEN {
        return Err(AppError::InvalidInput(
            "encrypted workflow secret is truncated".to_string(),
        ));
    }
    let (nonce_bytes, ciphertext) = raw.split_at(NONCE_LEN);
    let nonce_array: [u8; NONCE_LEN] = nonce_bytes
        .try_into()
        .map_err(|_| AppError::InvalidInput("invalid workflow secret nonce".to_string()))?;
    let unbound = UnboundKey::new(&AES_256_GCM, key)
        .map_err(|_| AppError::InvalidInput("invalid workflow secret key".to_string()))?;
    let opening_key = LessSafeKey::new(unbound);
    let mut in_out = ciphertext.to_vec();
    let plaintext = opening_key
        .open_in_place(
            Nonce::assume_unique_for_key(nonce_array),
            Aad::empty(),
            &mut in_out,
        )
        .map_err(|_| AppError::InvalidInput("failed to decrypt workflow secret".to_string()))?;
    String::from_utf8(plaintext.to_vec())
        .map_err(|_| AppError::InvalidInput("workflow secret is not utf8".to_string()))
}

pub fn load_existing_key(path: &Path) -> Result<Option<[u8; KEY_LEN]>> {
    if !path.exists() {
        return Ok(None);
    }
    let content = std::fs::read_to_string(path)?;
    let decoded = hex_decode(content.trim())?;
    let key: [u8; KEY_LEN] = decoded
        .try_into()
        .map_err(|_| AppError::InvalidInput("invalid workflow secret key file".to_string()))?;
    Ok(Some(key))
}

pub fn load_or_create_key(path: &Path) -> Result<[u8; KEY_LEN]> {
    if let Some(key) = load_existing_key(path)? {
        return Ok(key);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let rng = SystemRandom::new();
    let mut key = [0u8; KEY_LEN];
    rng.fill(&mut key).map_err(|_| {
        AppError::InvalidInput("failed to generate workflow secret key".to_string())
    })?;
    std::fs::write(path, hex_encode(&key))?;
    restrict_permissions(path);
    Ok(key)
}

fn restrict_permissions(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(metadata) = std::fs::metadata(path) {
            let mut permissions = metadata.permissions();
            permissions.set_mode(0o600);
            let _ = std::fs::set_permissions(path, permissions);
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

fn hex_decode(input: &str) -> Result<Vec<u8>> {
    let bytes = input.as_bytes();
    if bytes.len() % 2 != 0 {
        return Err(AppError::InvalidInput(
            "invalid encrypted workflow secret".to_string(),
        ));
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks(2) {
        let high = hex_nibble(pair[0])?;
        let low = hex_nibble(pair[1])?;
        out.push((high << 4) | low);
    }
    Ok(out)
}

fn hex_nibble(byte: u8) -> Result<u8> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(AppError::InvalidInput(
            "invalid encrypted workflow secret".to_string(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_encrypt_decrypt() {
        let key = [7u8; KEY_LEN];
        let encrypted = encrypt("top-secret", &key).expect("encrypt");
        assert!(is_encrypted(&encrypted));
        assert!(!encrypted.contains("top-secret"));
        let decrypted = decrypt(&encrypted, &key).expect("decrypt");
        assert_eq!(decrypted, "top-secret");
    }

    #[test]
    fn decrypt_rejects_wrong_key() {
        let encrypted = encrypt("top-secret", &[1u8; KEY_LEN]).expect("encrypt");
        let result = decrypt(&encrypted, &[2u8; KEY_LEN]);
        assert!(result.is_err());
    }
}
