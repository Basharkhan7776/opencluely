#[cfg(target_os = "windows")]
mod imp {
    use std::slice;
    use windows::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree,
        CredReadW, CredWriteW,
    };
    use windows::core::{HSTRING, PWSTR};

    const CREDENTIAL_PREFIX: &str = "OpenCluely:BYOK:";

    fn target_name(provider: &str) -> String {
        format!(
            "{CREDENTIAL_PREFIX}{}",
            provider.trim().to_ascii_lowercase()
        )
    }

    pub fn store_api_key(provider: &str, secret: &str) -> Result<(), String> {
        let trimmed = secret.trim();
        if trimmed.is_empty() {
            return delete_api_key(provider);
        }

        let target = HSTRING::from(target_name(provider));
        let mut secret_bytes = trimmed.as_bytes().to_vec();
        let user = HSTRING::from("opencluely-local-user");

        let cred = CREDENTIALW {
            Flags: Default::default(),
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target.as_ptr().cast_mut()),
            Comment: PWSTR::null(),
            LastWritten: Default::default(),
            CredentialBlobSize: secret_bytes.len() as u32,
            CredentialBlob: secret_bytes.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: std::ptr::null_mut(),
            TargetAlias: PWSTR::null(),
            UserName: PWSTR(user.as_ptr().cast_mut()),
        };

        unsafe { CredWriteW(&cred, 0) }
            .map_err(|e| format!("CredWriteW failed for provider `{provider}`: {e}"))
    }

    pub fn load_api_key(provider: &str) -> Option<String> {
        let target = HSTRING::from(target_name(provider));
        let mut cred_ptr: *mut CREDENTIALW = std::ptr::null_mut();

        let ok = unsafe { CredReadW(&target, CRED_TYPE_GENERIC, None, &mut cred_ptr) };
        if ok.is_err() || cred_ptr.is_null() {
            return None;
        }

        let extracted = unsafe {
            let cred = &*cred_ptr;
            if cred.CredentialBlob.is_null() || cred.CredentialBlobSize == 0 {
                None
            } else {
                let bytes =
                    slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize);
                String::from_utf8(bytes.to_vec()).ok()
            }
        };
        unsafe {
            CredFree(cred_ptr.cast());
        }
        extracted.filter(|s| !s.is_empty())
    }

    pub fn delete_api_key(provider: &str) -> Result<(), String> {
        let target = HSTRING::from(target_name(provider));
        let _ = unsafe { CredDeleteW(&target, CRED_TYPE_GENERIC, None) };
        Ok(())
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use std::collections::BTreeMap;
    use std::fs;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, OnceLock};

    static SECRETS_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

    fn lock() -> &'static Mutex<()> {
        SECRETS_LOCK.get_or_init(|| Mutex::new(()))
    }

    fn normalize_provider(provider: &str) -> String {
        provider.trim().to_ascii_lowercase()
    }

    fn secrets_file_path() -> PathBuf {
        if let Some(override_path) = std::env::var_os("OPENCLUELY_SECRETS_FILE")
            && !override_path.is_empty()
        {
            return PathBuf::from(override_path);
        }
        let base_config = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|v| !v.is_empty())
                    .map(|h| PathBuf::from(h).join(".config"))
            })
            .unwrap_or_else(std::env::temp_dir);
        base_config.join("dev.opencluely.app").join("secrets.json")
    }

    fn read_map(path: &Path) -> BTreeMap<String, String> {
        let Ok(raw) = fs::read_to_string(path) else {
            return BTreeMap::new();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    fn write_map(path: &Path, map: &BTreeMap<String, String>) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed creating secrets directory: {e}"))?;
            #[cfg(unix)]
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }
        let serialized = serde_json::to_string_pretty(map)
            .map_err(|e| format!("failed serializing secrets: {e}"))?;
        let tmp_path = path.with_extension("json.tmp");
        fs::write(&tmp_path, serialized)
            .map_err(|e| format!("failed writing temporary secrets file: {e}"))?;
        #[cfg(unix)]
        fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600))
            .map_err(|e| format!("failed restricting secrets file permissions: {e}"))?;
        fs::rename(&tmp_path, path).map_err(|e| format!("failed finalizing secrets file: {e}"))
    }

    pub(super) fn store_at(path: &Path, provider: &str, secret: &str) -> Result<(), String> {
        let trimmed = secret.trim();
        if trimmed.is_empty() {
            return delete_at(path, provider);
        }
        let _guard = lock()
            .lock()
            .map_err(|_| "secrets lock poisoned".to_string())?;
        let mut map = read_map(path);
        map.insert(normalize_provider(provider), trimmed.to_string());
        write_map(path, &map)
    }

    pub(super) fn load_at(path: &Path, provider: &str) -> Option<String> {
        let _guard = lock().lock().ok()?;
        let map = read_map(path);
        map.get(&normalize_provider(provider))
            .filter(|s| !s.is_empty())
            .cloned()
    }

    pub(super) fn delete_at(path: &Path, provider: &str) -> Result<(), String> {
        let _guard = lock()
            .lock()
            .map_err(|_| "secrets lock poisoned".to_string())?;
        if !path.exists() {
            return Ok(());
        }
        let mut map = read_map(path);
        if map.remove(&normalize_provider(provider)).is_some() {
            write_map(path, &map)?;
        }
        Ok(())
    }

    pub fn store_api_key(provider: &str, secret: &str) -> Result<(), String> {
        store_at(&secrets_file_path(), provider, secret)
    }

    pub fn load_api_key(provider: &str) -> Option<String> {
        load_at(&secrets_file_path(), provider)
    }

    pub fn delete_api_key(provider: &str) -> Result<(), String> {
        delete_at(&secrets_file_path(), provider)
    }
}

/// Persists a provider API key inside OS Credential Manager (Windows) or restricted config store (Unix).
pub fn store_api_key(provider: &str, secret: &str) -> Result<(), String> {
    imp::store_api_key(provider, secret)
}

/// Retrieves a stored provider API key if present.
pub fn load_api_key(provider: &str) -> Option<String> {
    imp::load_api_key(provider)
}

/// Removes a stored provider API key.
pub fn delete_api_key(provider: &str) -> Result<(), String> {
    imp::delete_api_key(provider)
}

/// Redacts common API key prefixes and bearer secrets before writing diagnostics or logs.
pub fn redact_sensitive_tokens(text: &str) -> String {
    text.split_whitespace()
        .map(|token| {
            let lower = token.to_ascii_lowercase();
            if token.starts_with("AIza")
                || token.starts_with("sk-")
                || token.starts_with("gsk_")
                || lower.starts_with("bearer=")
            {
                "[REDACTED]".to_string()
            } else {
                token.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_sensitive_tokens_masks_provider_secrets() {
        let msg = "Authorization failed using AIzaSyTest123456 and sk-proj-abc123 on endpoint";
        let sanitized = redact_sensitive_tokens(msg);
        assert!(!sanitized.contains("AIzaSyTest123456"));
        assert!(!sanitized.contains("sk-proj-abc123"));
        assert!(sanitized.contains("[REDACTED]"));
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn unix_secret_store_persists_restricts_and_deletes_keys() {
        let dir = std::env::temp_dir().join("opencluely_secrets_test");
        let path = dir.join("secrets.json");
        let _ = std::fs::remove_dir_all(&dir);

        imp::store_at(&path, "Gemini", "  AIzaTestKey123  ").expect("store key");
        assert_eq!(
            imp::load_at(&path, "gemini").as_deref(),
            Some("AIzaTestKey123")
        );

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path)
                .expect("secrets file metadata")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }

        imp::store_at(&path, "gemini", "   ").expect("empty value deletes key");
        assert_eq!(imp::load_at(&path, "gemini"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
