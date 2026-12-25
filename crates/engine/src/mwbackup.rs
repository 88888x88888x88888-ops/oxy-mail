// SPDX-FileCopyrightText: 88
// SPDX-License-Identifier: MIT OR Apache-2.0
//! MailWing `.mwbackup` encrypted backup import/export.
//!
//! Byte-for-byte compatible with MailWing's `BackupService` (`format = "mailwing-backup"`,
//! `version = 1`, PBKDF2-HMAC-SHA256 + HMAC-SHA256 CTR stream + Encrypt-then-MAC with domain
//! `"mailwing-backup-v1"`).

use std::num::NonZeroU32;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use zeroize::Zeroizing;

pub const FORMAT: &str = "mailwing-backup";
pub const VERSION: u32 = 1;
pub const DEFAULT_ITERATIONS: u32 = 60_000;
pub const MIN_ITERATIONS: u32 = 1_000;
pub const MAX_ITERATIONS: u32 = 500_000;
pub const MAX_BACKUP_BYTES: usize = 5 * 1024 * 1024;
const MAC_DOMAIN: &[u8] = b"mailwing-backup-v1";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum BackupError {
    #[error("passphrase cannot be empty")]
    EmptyPassphrase,
    #[error("invalid backup format")]
    InvalidFormat,
    #[error("unsupported backup version")]
    UnsupportedVersion,
    #[error("incorrect passphrase or corrupted backup file")]
    WrongPassphraseOrCorrupted,
    #[error("crypto error")]
    Crypto,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupAccount {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default = "default_provider")]
    pub provider_id: String,
    #[serde(default = "default_color")]
    pub color_hex: String,
    #[serde(default)]
    pub badge_label: String,
    #[serde(default)]
    pub auth_method: String,
    #[serde(default)]
    pub imap_host: String,
    #[serde(default = "default_imap_port")]
    pub imap_port: u16,
    #[serde(default = "default_true")]
    pub imap_use_ssl: bool,
    #[serde(default)]
    pub smtp_host: String,
    #[serde(default = "default_smtp_port")]
    pub smtp_port: u16,
    #[serde(default = "default_true")]
    pub smtp_use_ssl: bool,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: String,
    #[serde(default)]
    pub token_expires_at_ms: i64,
    #[serde(default)]
    pub oauth_client_id: String,
    #[serde(default)]
    pub oauth_client_secret: String,
    #[serde(default)]
    pub signature: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_provider() -> String {
    "custom".to_string()
}
fn default_color() -> String {
    "#4F704A".to_string()
}
fn default_imap_port() -> u16 {
    993
}
fn default_smtp_port() -> u16 {
    465
}
fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BackupPayload {
    #[serde(default)]
    pub accounts: Vec<BackupAccount>,
    #[serde(default)]
    pub trusted_senders: Vec<String>,
    #[serde(default)]
    pub settings: serde_json::Value,
}

#[derive(Debug, Serialize, Deserialize)]
struct Envelope {
    format: String,
    version: u32,
    kdf: String,
    iterations: u32,
    salt: String,
    nonce: String,
    ciphertext: String,
    mac: String,
}

/// Validates whether `raw` looks like a structurally valid `.mwbackup` envelope.
pub fn is_valid_envelope(raw: &str) -> bool {
    if raw.is_empty() || raw.len() > MAX_BACKUP_BYTES {
        return false;
    }
    let Ok(env) = serde_json::from_str::<Envelope>(raw) else {
        return false;
    };
    env.format == FORMAT
        && env.version == VERSION
        && (MIN_ITERATIONS..=MAX_ITERATIONS).contains(&env.iterations)
        && !env.salt.is_empty()
        && !env.nonce.is_empty()
        && !env.ciphertext.is_empty()
        && !env.mac.is_empty()
}

#[cfg(not(target_arch = "wasm32"))]
fn derive_keys(passphrase: &[u8], salt: &[u8], iterations: u32) -> Result<(Zeroizing<[u8; 32]>, Zeroizing<[u8; 32]>), BackupError> {
    let iters = NonZeroU32::new(iterations).ok_or(BackupError::InvalidFormat)?;
    let mut derived = Zeroizing::new([0u8; 64]);
    ring::pbkdf2::derive(ring::pbkdf2::PBKDF2_HMAC_SHA256, iters, salt, passphrase, &mut derived[..]);
    let mut enc_key = Zeroizing::new([0u8; 32]);
    let mut mac_key = Zeroizing::new([0u8; 32]);
    enc_key.copy_from_slice(&derived[..32]);
    mac_key.copy_from_slice(&derived[32..64]);
    Ok((enc_key, mac_key))
}

#[cfg(not(target_arch = "wasm32"))]
fn xor_prf_ctr(enc_key: &[u8; 32], nonce: &[u8], input: &[u8]) -> Vec<u8> {
    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, enc_key);
    let mut out = Vec::with_capacity(input.len());
    let mut counter_input = Vec::with_capacity(nonce.len().saturating_add(4));
    counter_input.extend_from_slice(nonce);
    counter_input.extend_from_slice(&[0u8; 4]);
    let nlen = nonce.len();
    let mut offset = 0usize;
    let mut counter = 0u32;
    while offset < input.len() {
        let be = counter.to_be_bytes();
        counter_input[nlen..nlen + 4].copy_from_slice(&be);
        let tag = ring::hmac::sign(&key, &counter_input);
        let ks = tag.as_ref();
        let take = ks.len().min(input.len().saturating_sub(offset));
        for i in 0..take {
            out.push(input[offset + i] ^ ks[i]);
        }
        offset = offset.saturating_add(take);
        counter = counter.wrapping_add(1);
    }
    out
}

#[cfg(not(target_arch = "wasm32"))]
fn compute_mac(mac_key: &[u8; 32], salt: &[u8], nonce: &[u8], ciphertext: &[u8]) -> ring::hmac::Tag {
    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, mac_key);
    let mut ctx = ring::hmac::Context::with_key(&key);
    ctx.update(MAC_DOMAIN);
    ctx.update(salt);
    ctx.update(nonce);
    ctx.update(ciphertext);
    ctx.sign()
}

fn b64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 { u32::from(chunk[1]) } else { 0 };
        let b2 = if chunk.len() > 2 { u32::from(chunk[2]) } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

fn b64_decode(s: &str) -> Result<Vec<u8>, BackupError> {
    fn val(b: u8) -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some(u32::from(b - b'A')),
            b'a'..=b'z' => Some(u32::from(b - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(b - b'0') + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !clean.len().is_multiple_of(4) {
        return Err(BackupError::InvalidFormat);
    }
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    for chunk in clean.chunks_exact(4) {
        let a = val(chunk[0]).ok_or(BackupError::InvalidFormat)?;
        let b = val(chunk[1]).ok_or(BackupError::InvalidFormat)?;
        let pad_c = chunk[2] == b'=';
        let pad_d = chunk[3] == b'=';
        let c = if pad_c { 0 } else { val(chunk[2]).ok_or(BackupError::InvalidFormat)? };
        let d = if pad_d { 0 } else { val(chunk[3]).ok_or(BackupError::InvalidFormat)? };
        let n = (a << 18) | (b << 12) | (c << 6) | d;
        out.push(((n >> 16) & 0xff) as u8);
        if !pad_c {
            out.push(((n >> 8) & 0xff) as u8);
        }
        if !pad_d {
            out.push((n & 0xff) as u8);
        }
    }
    Ok(out)
}

/// Encrypts a [`BackupPayload`] into a MailWing-compatible `.mwbackup` JSON envelope.
#[cfg(not(target_arch = "wasm32"))]
pub fn encrypt_payload(payload: &BackupPayload, passphrase: &str, iterations: u32) -> Result<String, BackupError> {
    if passphrase.is_empty() {
        return Err(BackupError::EmptyPassphrase);
    }
    if !(MIN_ITERATIONS..=MAX_ITERATIONS).contains(&iterations) {
        return Err(BackupError::InvalidFormat);
    }
    let rng = ring::rand::SystemRandom::new();
    let mut salt = [0u8; 16];
    let mut nonce = [0u8; 16];
    ring::rand::SecureRandom::fill(&rng, &mut salt).map_err(|_| BackupError::Crypto)?;
    ring::rand::SecureRandom::fill(&rng, &mut nonce).map_err(|_| BackupError::Crypto)?;
    let (enc_key, mac_key) = derive_keys(passphrase.as_bytes(), &salt, iterations)?;
    let plain = Zeroizing::new(serde_json::to_vec(payload).map_err(|_| BackupError::InvalidFormat)?);
    let ciphertext = xor_prf_ctr(&enc_key, &nonce, &plain);
    let mac = compute_mac(&mac_key, &salt, &nonce, &ciphertext);
    let env = Envelope {
        format: FORMAT.to_string(),
        version: VERSION,
        kdf: "pbkdf2-hmac-sha256".to_string(),
        iterations,
        salt: b64_encode(&salt),
        nonce: b64_encode(&nonce),
        ciphertext: b64_encode(&ciphertext),
        mac: b64_encode(mac.as_ref()),
    };
    serde_json::to_string_pretty(&env).map_err(|_| BackupError::InvalidFormat)
}

/// Decrypts a MailWing `.mwbackup` JSON envelope using the provided passphrase.
#[cfg(not(target_arch = "wasm32"))]
pub fn decrypt_payload(raw: &str, passphrase: &str) -> Result<BackupPayload, BackupError> {
    if passphrase.is_empty() {
        return Err(BackupError::EmptyPassphrase);
    }
    if raw.is_empty() || raw.len() > MAX_BACKUP_BYTES {
        return Err(BackupError::InvalidFormat);
    }
    let env: Envelope = serde_json::from_str(raw).map_err(|_| BackupError::InvalidFormat)?;
    if env.format != FORMAT {
        return Err(BackupError::InvalidFormat);
    }
    if env.version != VERSION {
        return Err(BackupError::UnsupportedVersion);
    }
    if !(MIN_ITERATIONS..=MAX_ITERATIONS).contains(&env.iterations) {
        return Err(BackupError::InvalidFormat);
    }
    let salt = b64_decode(&env.salt)?;
    let nonce = b64_decode(&env.nonce)?;
    let ciphertext = b64_decode(&env.ciphertext)?;
    let mac = b64_decode(&env.mac)?;
    if salt.len() < 16 || nonce.len() < 16 || mac.len() != 32 {
        return Err(BackupError::InvalidFormat);
    }
    let (enc_key, mac_key) = derive_keys(passphrase.as_bytes(), &salt, env.iterations)?;
    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &*mac_key);
    let mut data = Vec::with_capacity(MAC_DOMAIN.len() + salt.len() + nonce.len() + ciphertext.len());
    data.extend_from_slice(MAC_DOMAIN);
    data.extend_from_slice(&salt);
    data.extend_from_slice(&nonce);
    data.extend_from_slice(&ciphertext);
    ring::hmac::verify(&key, &data, &mac).map_err(|_| BackupError::WrongPassphraseOrCorrupted)?;
    let plain = Zeroizing::new(xor_prf_ctr(&enc_key, &nonce, &ciphertext));
    let payload: BackupPayload = serde_json::from_slice(&plain).map_err(|_| BackupError::WrongPassphraseOrCorrupted)?;
    Ok(payload)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    fn sample_payload() -> BackupPayload {
        BackupPayload {
            accounts: vec![BackupAccount {
                id: "acc-1".to_string(),
                name: "Личная".to_string(),
                email: "user@example.com".to_string(),
                provider_id: "gmail".to_string(),
                color_hex: "#4F704A".to_string(),
                badge_label: "Л".to_string(),
                auth_method: "password".to_string(),
                imap_host: "imap.gmail.com".to_string(),
                imap_port: 993,
                imap_use_ssl: true,
                smtp_host: "smtp.gmail.com".to_string(),
                smtp_port: 465,
                smtp_use_ssl: true,
                username: "user@example.com".to_string(),
                password: "app-password-demo".to_string(),
                access_token: String::new(),
                refresh_token: String::new(),
                token_expires_at_ms: 0,
                oauth_client_id: String::new(),
                oauth_client_secret: String::new(),
                signature: "88".to_string(),
                enabled: true,
            }],
            trusted_senders: vec!["wife@example.com".to_string()],
            settings: serde_json::json!({"lang": "ru"}),
        }
    }

    #[test]
    fn roundtrip_encrypt_decrypt() {
        let p = sample_payload();
        let raw = encrypt_payload(&p, "strong-pass-123", 1_000).unwrap_or_default();
        assert!(is_valid_envelope(&raw));
        let dec = decrypt_payload(&raw, "strong-pass-123");
        assert_eq!(dec, Ok(p));
    }

    #[test]
    fn wrong_passphrase_fails_mac() {
        let p = sample_payload();
        let raw = encrypt_payload(&p, "correct", 1_000).unwrap_or_default();
        let err = decrypt_payload(&raw, "wrong");
        assert_eq!(err, Err(BackupError::WrongPassphraseOrCorrupted));
    }

    #[test]
    fn rejects_empty_passphrase_and_bad_envelope() {
        let p = sample_payload();
        assert_eq!(encrypt_payload(&p, "", 1_000), Err(BackupError::EmptyPassphrase));
        assert!(!is_valid_envelope("{}"));
        assert_eq!(decrypt_payload("{}", "abc"), Err(BackupError::InvalidFormat));
    }
}
