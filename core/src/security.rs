// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Protect (AES-256) and Unlock.

use crate::error::{Error, Result};
use crate::pdf;
use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
use lopdf::{EncryptionState, EncryptionVersion, Permissions};
use std::collections::BTreeMap;
use std::sync::Arc;
use zeroize::Zeroizing;

pub const MIN_PASSWORD_CHARS: usize = 4;

/// Protect PDF: requires `password` to open. The password is used exactly as
/// typed (not trimmed). Owner password defaults to a random value so the
/// permissions cannot be lifted with the user password alone.
pub fn protect(bytes: &[u8], current_password: Option<&str>, password: &str) -> Result<Vec<u8>> {
    if password.trim().is_empty() {
        return Err(Error::invalid("type a password"));
    }
    if password.chars().count() < MIN_PASSWORD_CHARS {
        return Err(Error::invalid("use a password of 4 or more characters"));
    }
    let mut doc = pdf::open(bytes, current_password)?;
    let mut key = Zeroizing::new([0u8; 32]);
    getrandom::fill(&mut key[..]).map_err(|e| Error::Other(format!("random: {e}")))?;
    let mut owner_raw = Zeroizing::new([0u8; 24]);
    getrandom::fill(&mut owner_raw[..]).map_err(|e| Error::Other(format!("random: {e}")))?;
    let owner: Zeroizing<String> =
        Zeroizing::new(owner_raw.iter().map(|b| format!("{b:02x}")).collect());
    let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    let version = EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        file_encryption_key: &key[..],
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: owner.as_str(),
        user_password: password,
        permissions: Permissions::all(),
    };
    let state =
        EncryptionState::try_from(version).map_err(|e| Error::Other(format!("encryption: {e}")))?;
    if doc.trailer.get(b"ID").is_err() {
        let mut id = [0u8; 16];
        getrandom::fill(&mut id).map_err(|e| Error::Other(format!("random: {e}")))?;
        let s = lopdf::Object::String(id.to_vec(), lopdf::StringFormat::Hexadecimal);
        doc.trailer
            .set("ID", lopdf::Object::Array(vec![s.clone(), s]));
    }
    // Encrypt object by object; object streams would hide strings from the
    // per-object encryption, so save classically.
    doc.encrypt(&state)
        .map_err(|e| Error::Other(format!("encryption: {e}")))?;
    pdf::save_classic(&mut doc)
}

/// Unlock PDF: only works with the correct password (or none for owner-only files).
pub fn unlock(bytes: &[u8], password: &str) -> Result<Vec<u8>> {
    let encrypted = is_encrypted(bytes);
    if !encrypted {
        return Err(Error::invalid("this PDF is not password protected"));
    }
    let mut doc = match pdf::open(bytes, Some(password)) {
        Ok(doc) => doc,
        Err(Error::PasswordRequired) => return Err(Error::WrongPassword),
        Err(e) => return Err(e),
    };
    doc.prune_objects();
    pdf::save(&mut doc)
}

/// True when the file is encrypted (with a user password or owner-only).
pub fn is_encrypted(bytes: &[u8]) -> bool {
    let options = lopdf::LoadOptions {
        password: Some(String::new()),
        ..Default::default()
    };
    match lopdf::Document::load_mem_with_options(bytes, options) {
        Ok(doc) => doc.is_encrypted() || doc.was_encrypted(),
        Err(lopdf::Error::InvalidPassword) | Err(lopdf::Error::Decryption(_)) => true,
        Err(_) => false,
    }
}
