//! Direct Win32 Credential Manager storage for Sable's OpenRouter key.
//!
//! Secrets live in Windows Credential Manager. Portable installs use separate targets.
//! No secret bytes are ever logged, Debug-printed, persisted to JSON, or sent to WebView2.

use serde::{Deserialize, Serialize};
use std::fmt;
use windows::core::PWSTR;
use windows::Win32::Foundation::{ERROR_NOT_FOUND, FILETIME};
use windows::Win32::Security::Credentials::{
    CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_FLAGS,
    CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
};

/// Sable's own Windows Credential Manager target.
pub const SABLE_TARGET: &str = "openrouter.Sable";
const ELEVEN: &str = "elevenlabs.Sable";
pub fn has_eleven_key() -> bool {
    target_exists(ELEVEN)
}
pub fn save_eleven_key(key: &str) -> Result<(), String> {
    write_target_with_meta(ELEVEN, "elevenlabs", "Sable ElevenLabs API key", key)
}
pub(crate) fn read_eleven_key() -> Option<SecretKey> {
    read_target(ELEVEN)
}
pub fn clear_eleven_key() -> Result<(), String> {
    delete_target(ELEVEN)
}
/// Legacy Obsidian Shell target (checked only on explicit migration).
pub const LEGACY_OBSIDIAN_TARGET: &str = "openrouter.ObsidianShell";
/// Standalone Vellum's Windows Credential Manager target (read-only opt-in import).
pub const VELLUM_TARGET: &str = "openrouter.Vellum";
/// Sable's optional Deepgram live-preview Credential Manager target.
pub const SABLE_DEEPGRAM_TARGET: &str = "deepgram.Sable";
/// Legacy Obsidian Shell Deepgram target (checked only on explicit migration).
pub const LEGACY_OBSIDIAN_DEEPGRAM_TARGET: &str = "deepgram.ObsidianShell";
/// Standalone Vellum's optional Deepgram Credential Manager target (read-only opt-in import).
pub const VELLUM_DEEPGRAM_TARGET: &str = "deepgram.Vellum";

/// Safe, non-secret status reported over IPC to the Settings UI.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct KeyStatus {
    pub has_key: bool,
    pub vellum_key_available: bool,
    pub has_deepgram_key: bool,
    pub vellum_deepgram_key_available: bool,
}

/// In-memory API key wrapper that scrubs its bytes on drop and never exposes
/// secret text through `Debug` or `Display`.
pub struct SecretKey(String);

impl SecretKey {
    /// A made-up key for a server on this PC in tests.
    #[cfg(test)]
    pub(crate) fn fixture() -> Self {
        Self("fixture".into())
    }
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretKey([REDACTED])")
    }
}

impl Drop for SecretKey {
    fn drop(&mut self) {
        // SAFETY: zeroing the owned UTF-8 buffer with NUL bytes preserves valid UTF-8.
        unsafe {
            let bytes = self.0.as_bytes_mut();
            for b in bytes {
                std::ptr::write_volatile(b, 0);
            }
        }
    }
}

fn scoped_target(target: &str, portable: bool) -> Vec<u16> {
    // External targets are only read for explicit imports.
    if portable && target.ends_with(".Sable") {
        to_wide_null(&format!("{target}.Portable"))
    } else {
        to_wide_null(target)
    }
}

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn zero_slice(buf: &mut [u8]) {
    for b in buf {
        unsafe { std::ptr::write_volatile(b, 0) }
    }
}

fn decode_blob(blob: &[u8]) -> Option<String> {
    if blob.is_empty() {
        return None;
    }
    // Windows Generic credentials written by `keyring` and native Win32 APIs store UTF-16LE
    // without a trailing NUL. Fall back to UTF-8 if a blob has odd length or isn't UTF-16.
    if blob.len().is_multiple_of(2) {
        let mut units = Vec::with_capacity(blob.len() / 2);
        for &pair in blob.as_chunks::<2>().0 {
            units.push(u16::from_le_bytes(pair));
        }
        // Reject raw ASCII UTF-8 misread as UTF-16 (where high bytes are non-zero ASCII chars).
        let looks_utf16_ascii = units.iter().all(|&u| u != 0 && u < 0x0080);
        if looks_utf16_ascii {
            if let Ok(s) = String::from_utf16(&units) {
                let trimmed = s.trim_end_matches('\0').trim().to_owned();
                if !trimmed.is_empty() {
                    return Some(trimmed);
                }
            }
        } else if let Ok(utf8) = std::str::from_utf8(blob) {
            let trimmed = utf8.trim_end_matches('\0').trim().to_owned();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        } else if let Ok(s) = String::from_utf16(&units) {
            let trimmed = s.trim_end_matches('\0').trim().to_owned();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    std::str::from_utf8(blob)
        .ok()
        .map(|s| s.trim_end_matches('\0').trim().to_owned())
        .filter(|s| !s.is_empty())
}

fn read_target(target: &str) -> Option<SecretKey> {
    read_bound(target, None)
}

fn read_bound(target: &str, endpoint: Option<&str>) -> Option<SecretKey> {
    let target_w = scoped_target(target, platform_win::storage::portable());
    let mut ptr: *mut CREDENTIALW = std::ptr::null_mut();
    unsafe {
        if CredReadW(
            windows::core::PCWSTR(target_w.as_ptr()),
            CRED_TYPE_GENERIC,
            Some(0),
            &mut ptr,
        )
        .is_err()
            || ptr.is_null()
        {
            return None;
        }
        let cred = &*ptr;
        let extracted = if !cred.CredentialBlob.is_null() && cred.CredentialBlobSize > 0 {
            let slice =
                std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize);
            let matches = endpoint.is_none_or(|url| {
                !cred.UserName.is_null()
                    && cred
                        .UserName
                        .as_wide()
                        .iter()
                        .copied()
                        .eq(url.encode_utf16())
            });
            let out = if matches {
                decode_blob(slice).map(SecretKey)
            } else {
                None
            };
            // Scrub the system-allocated copy before freeing.
            let mut_slice = std::slice::from_raw_parts_mut(
                cred.CredentialBlob,
                cred.CredentialBlobSize as usize,
            );
            zero_slice(mut_slice);
            out
        } else {
            None
        };
        CredFree(ptr.cast());
        extracted
    }
}

fn target_exists(target: &str) -> bool {
    let target_w = scoped_target(target, platform_win::storage::portable());
    let mut ptr: *mut CREDENTIALW = std::ptr::null_mut();
    unsafe {
        if CredReadW(
            windows::core::PCWSTR(target_w.as_ptr()),
            CRED_TYPE_GENERIC,
            Some(0),
            &mut ptr,
        )
        .is_err()
            || ptr.is_null()
        {
            return false;
        }
        let cred = &*ptr;
        let has_data = !cred.CredentialBlob.is_null() && cred.CredentialBlobSize > 0;
        if has_data {
            let mut_slice = std::slice::from_raw_parts_mut(
                cred.CredentialBlob,
                cred.CredentialBlobSize as usize,
            );
            zero_slice(mut_slice);
        }
        CredFree(ptr.cast());
        has_data
    }
}

fn write_target(target: &str, key: &str) -> Result<(), String> {
    write_target_with_meta(target, "openrouter", "Sable OpenRouter API key", key)
}

fn write_target_with_meta(
    target: &str,
    user: &str,
    comment: &str,
    key: &str,
) -> Result<(), String> {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return Err("API key cannot be empty".into());
    }
    let units: Vec<u16> = trimmed.encode_utf16().collect();
    let mut blob = Vec::with_capacity(units.len() * 2);
    for u in units {
        blob.extend_from_slice(&u.to_le_bytes());
    }
    if blob.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
        zero_slice(&mut blob);
        return Err("API key exceeds Windows Credential Manager limit".into());
    }
    let mut target_w = scoped_target(target, platform_win::storage::portable());
    let mut user_w = to_wide_null(user);
    let mut comment_w = to_wide_null(comment);
    let cred = CREDENTIALW {
        Flags: CRED_FLAGS(0),
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target_w.as_mut_ptr()),
        Comment: PWSTR(comment_w.as_mut_ptr()),
        LastWritten: FILETIME::default(),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        AttributeCount: 0,
        Attributes: std::ptr::null_mut(),
        TargetAlias: PWSTR::null(),
        UserName: PWSTR(user_w.as_mut_ptr()),
    };
    let result = unsafe { CredWriteW(&cred, 0) };
    zero_slice(&mut blob);
    result.map_err(|e| format!("Could not store credential ({})", e.code().0))
}

fn delete_target(target: &str) -> Result<(), String> {
    let target_w = scoped_target(target, platform_win::storage::portable());
    match unsafe {
        CredDeleteW(
            windows::core::PCWSTR(target_w.as_ptr()),
            CRED_TYPE_GENERIC,
            Some(0),
        )
    } {
        Ok(()) => Ok(()),
        Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => Ok(()),
        Err(e) => Err(format!("Could not remove credential ({})", e.code().0)),
    }
}

/// Whether Sable has its own OpenRouter key stored in Credential Manager.
pub fn has_key() -> bool {
    target_exists(SABLE_TARGET)
}

fn connector_target(id: &str) -> Result<String, String> {
    if !platform_win::preferences::connector_id(id) {
        return Err("Invalid connector ID".into());
    }
    Ok(format!("connector.{id}.Sable"))
}

// Bind the credential to the complete endpoint. An edited URL must never
// receive another server's bearer token, even if it keeps the same ID.
pub(crate) fn connector_token(id: &str, url: &str) -> Option<SecretKey> {
    read_bound(&connector_target(id).ok()?, Some(url))
}

pub fn has_connector_token(id: &str, url: &str) -> bool {
    connector_token(id, url).is_some()
}

pub(crate) fn save_connector_token(id: &str, url: &str, token: &str) -> Result<(), String> {
    write_target_with_meta(&connector_target(id)?, url, "Sable MCP bearer token", token)
}

pub fn clear_connector_token(id: &str) -> Result<(), String> {
    delete_target(&connector_target(id)?)
}

/// Store an OpenRouter key in Sable's Credential Manager entry.
pub fn save_key(key: &str) -> Result<(), String> {
    write_target(SABLE_TARGET, key)
}

/// Remove Sable's OpenRouter key from Credential Manager.
pub fn clear_key() -> Result<(), String> {
    delete_target(SABLE_TARGET)
}

/// Explicit opt-in migration from legacy `openrouter.ObsidianShell` into `openrouter.Sable`.
pub fn migrate_legacy_obsidian_key() -> Result<bool, String> {
    let Some(secret) = read_target(LEGACY_OBSIDIAN_TARGET) else {
        return Ok(false);
    };
    write_target(SABLE_TARGET, secret.as_str())?;
    drop(secret);
    Ok(true)
}

/// Whether standalone Vellum has an OpenRouter key stored in Credential Manager.
/// Never reads or returns the secret value.
pub fn vellum_key_available() -> bool {
    target_exists(VELLUM_TARGET)
}

/// Explicit user-triggered read-only copy from `openrouter.Vellum` into
/// `openrouter.Sable`. Never called automatically on startup.
pub fn import_vellum_key() -> Result<bool, String> {
    let Some(secret) = read_target(VELLUM_TARGET) else {
        return Ok(false);
    };
    write_target(SABLE_TARGET, secret.as_str())?;
    drop(secret);
    Ok(true)
}

/// Whether Sable has its own Deepgram key stored in Credential Manager.
pub fn has_deepgram_key() -> bool {
    target_exists(SABLE_DEEPGRAM_TARGET)
}

/// Store a Deepgram key in Sable's Credential Manager entry.
pub fn save_deepgram_key(key: &str) -> Result<(), String> {
    write_target_with_meta(
        SABLE_DEEPGRAM_TARGET,
        "deepgram",
        "Sable Deepgram API key",
        key,
    )
}

/// Remove Sable's Deepgram key from Credential Manager.
pub fn clear_deepgram_key() -> Result<(), String> {
    delete_target(SABLE_DEEPGRAM_TARGET)
}

/// Explicit opt-in migration from legacy `deepgram.ObsidianShell` into `deepgram.Sable`.
pub fn migrate_legacy_obsidian_deepgram_key() -> Result<bool, String> {
    let Some(secret) = read_target(LEGACY_OBSIDIAN_DEEPGRAM_TARGET) else {
        return Ok(false);
    };
    save_deepgram_key(secret.as_str())?;
    drop(secret);
    Ok(true)
}

/// Whether standalone Vellum has a Deepgram key stored in Credential Manager.
pub fn vellum_deepgram_key_available() -> bool {
    target_exists(VELLUM_DEEPGRAM_TARGET)
}

/// Explicit user-triggered read-only copy from `deepgram.Vellum` into
/// `deepgram.Sable`. Never called automatically on startup.
pub fn import_vellum_deepgram_key() -> Result<bool, String> {
    let Some(secret) = read_target(VELLUM_DEEPGRAM_TARGET) else {
        return Ok(false);
    };
    save_deepgram_key(secret.as_str())?;
    drop(secret);
    Ok(true)
}

/// Non-secret boolean summary safe to serialize over Settings IPC.
pub fn status() -> KeyStatus {
    KeyStatus {
        has_key: has_key(),
        vellum_key_available: vellum_key_available(),
        has_deepgram_key: has_deepgram_key(),
        vellum_deepgram_key_available: vellum_deepgram_key_available(),
    }
}

/// Crate-internal secret lookup used solely to attach the Bearer header in `http.rs`.
pub(crate) fn read_key() -> Option<SecretKey> {
    read_target(SABLE_TARGET)
}

/// Crate-internal secret lookup used solely to attach the Deepgram Token header in `http.rs`.
pub(crate) fn read_deepgram_key() -> Option<SecretKey> {
    read_target(SABLE_DEEPGRAM_TARGET)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_credentials_do_not_alias_standard_or_redirect_imports() {
        for name in [
            SABLE_TARGET,
            ELEVEN,
            SABLE_DEEPGRAM_TARGET,
            "connector.x.Sable",
        ] {
            assert_ne!(scoped_target(name, true), scoped_target(name, false));
            assert_eq!(scoped_target(name, false), to_wide_null(name));
        }
        for source in [VELLUM_TARGET, LEGACY_OBSIDIAN_TARGET] {
            assert_eq!(scoped_target(source, true), to_wide_null(source));
        }
    }

    #[test]
    fn isolated_connector_token_is_bound_to_endpoint() {
        let id = format!("test-{}", std::process::id());
        let url = "https://example.invalid/mcp";
        assert!(connector_target("../bad").is_err());
        assert_eq!(
            connector_target(&id).unwrap(),
            format!("connector.{id}.Sable")
        );
        save_connector_token(&id, url, "ephemeral-fixture").unwrap();
        assert!(has_connector_token(&id, url));
        assert!(!has_connector_token(&id, "https://elsewhere.invalid"));
        assert_eq!(
            connector_token(&id, url).unwrap().as_str(),
            "ephemeral-fixture"
        );
        clear_connector_token(&id).unwrap();
        assert!(!has_connector_token(&id, url));
    }

    #[test]
    fn target_names_and_safe_ipc_status() {
        assert_eq!(SABLE_TARGET, "openrouter.Sable");
        assert_eq!(LEGACY_OBSIDIAN_TARGET, "openrouter.ObsidianShell");
        assert_eq!(VELLUM_TARGET, "openrouter.Vellum");
        assert_eq!(SABLE_DEEPGRAM_TARGET, "deepgram.Sable");
        assert_eq!(LEGACY_OBSIDIAN_DEEPGRAM_TARGET, "deepgram.ObsidianShell");
        assert_eq!(VELLUM_DEEPGRAM_TARGET, "deepgram.Vellum");
        assert_ne!(SABLE_TARGET, VELLUM_TARGET);
        assert_ne!(SABLE_DEEPGRAM_TARGET, VELLUM_DEEPGRAM_TARGET);

        let status = KeyStatus {
            has_key: true,
            vellum_key_available: true,
            has_deepgram_key: false,
            vellum_deepgram_key_available: true,
        };
        let encoded = serde_json::to_string(&status).unwrap();
        assert_eq!(
            encoded,
            r#"{"has_key":true,"vellum_key_available":true,"has_deepgram_key":false,"vellum_deepgram_key_available":true}"#
        );
        assert!(!encoded.contains("sk-"));
        assert!(!encoded.contains("dg-"));

        let secret = SecretKey("sk-or-v1-test-placeholder-only".into());
        assert_eq!(format!("{secret:?}"), "SecretKey([REDACTED])");
    }

    #[test]
    fn decodes_utf16le_and_utf8_blobs() {
        let sample = "sk-or-test-value";
        let utf16: Vec<u8> = sample
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        assert_eq!(decode_blob(&utf16).as_deref(), Some(sample));
        assert_eq!(decode_blob(sample.as_bytes()).as_deref(), Some(sample));
        assert_eq!(decode_blob(&[]), None);
    }

    #[test]
    fn credential_roundtrip_on_isolated_test_target() {
        let test_target = format!("openrouter.Sable.UnitTest.{}", std::process::id());
        let _ = delete_target(&test_target);
        assert!(!target_exists(&test_target));
        assert!(write_target(&test_target, "   ").is_err());

        write_target(&test_target, "test-ephemeral-token-value").unwrap();
        assert!(target_exists(&test_target));
        let loaded = read_target(&test_target).expect("credential stored");
        assert_eq!(loaded.as_str(), "test-ephemeral-token-value");
        drop(loaded);

        delete_target(&test_target).unwrap();
        assert!(!target_exists(&test_target));
        // Deleting an already absent credential is idempotent.
        delete_target(&test_target).unwrap();

        // Isolated Deepgram credential roundtrip.
        let dg_target = format!("deepgram.Sable.UnitTest.{}", std::process::id());
        let _ = delete_target(&dg_target);
        assert!(!target_exists(&dg_target));
        write_target_with_meta(
            &dg_target,
            "deepgram",
            "Unit test Deepgram",
            "dg-ephemeral-123",
        )
        .unwrap();
        assert!(target_exists(&dg_target));
        let loaded_dg = read_target(&dg_target).expect("deepgram credential stored");
        assert_eq!(loaded_dg.as_str(), "dg-ephemeral-123");
        assert_eq!(format!("{loaded_dg:?}"), "SecretKey([REDACTED])");
        drop(loaded_dg);
        delete_target(&dg_target).unwrap();
        assert!(!target_exists(&dg_target));
    }
}
