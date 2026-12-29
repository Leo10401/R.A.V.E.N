use anyhow::{anyhow, Context, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::RwLock;

#[cfg(target_os = "windows")]
mod dpapi {
    use anyhow::{anyhow, Result};
    use std::ptr;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            p_data_in: *mut DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *mut DataBlob,
            pv_reserved: *mut core::ffi::c_void,
            p_prompt_struct: *mut core::ffi::c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *mut DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *mut DataBlob,
            pv_reserved: *mut core::ffi::c_void,
            p_prompt_struct: *mut core::ffi::c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(h_mem: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    }

    pub fn protect(plaintext: &[u8]) -> Result<Vec<u8>> {
        let mut input = DataBlob {
            cb_data: plaintext.len() as u32,
            pb_data: plaintext.as_ptr() as *mut u8,
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &mut input,
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                0x01, // CRYPTPROTECT_UI_FORBIDDEN
                &mut output,
            )
        };
        if ok == 0 {
            return Err(anyhow!("Windows DPAPI CryptProtectData failed"));
        }
        let encrypted =
            unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize) }.to_vec();
        unsafe { LocalFree(output.pb_data as *mut core::ffi::c_void) };
        Ok(encrypted)
    }

    pub fn unprotect(ciphertext: &[u8]) -> Result<Vec<u8>> {
        let mut input = DataBlob {
            cb_data: ciphertext.len() as u32,
            pb_data: ciphertext.as_ptr() as *mut u8,
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &mut input,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                0x01, // CRYPTPROTECT_UI_FORBIDDEN
                &mut output,
            )
        };
        if ok == 0 {
            return Err(anyhow!("Windows DPAPI CryptUnprotectData failed"));
        }
        let decrypted =
            unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize) }.to_vec();
        unsafe { LocalFree(output.pb_data as *mut core::ffi::c_void) };
        Ok(decrypted)
    }
}

/// Windows DPAPI-encrypted persistent BYOK vault with multi-key rotation pools.
/// Keys are encrypted per Windows user login and stored at `.voice-os-data/vault.dpapi`.
pub struct KeyVault {
    vault_path: PathBuf,
    pools: RwLock<HashMap<String, Vec<String>>>,
    cursors: RwLock<HashMap<String, AtomicUsize>>,
}

impl KeyVault {
    pub fn new() -> Self {
        let target = Self::default_vault_path();
        // Auto-migrate legacy CWD `.voice-os-data/vault.dpapi` so existing saved keys carry over.
        let legacy = PathBuf::from(".voice-os-data/vault.dpapi");
        if !target.exists() && legacy.exists() && legacy != target {
            if let Some(parent) = target.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::copy(&legacy, &target);
        }
        Self::at_path(target)
    }

    fn default_vault_path() -> PathBuf {
        #[cfg(target_os = "windows")]
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata).join("voice-os").join("vault.dpapi");
            }
        }
        PathBuf::from(".voice-os-data/vault.dpapi")
    }

    pub fn at_path(vault_path: PathBuf) -> Self {
        let initial = Self::read_vault_file(&vault_path).unwrap_or_default();
        Self {
            vault_path,
            pools: RwLock::new(initial),
            cursors: RwLock::new(HashMap::new()),
        }
    }

    fn read_vault_file(path: &Path) -> Result<HashMap<String, Vec<String>>> {
        if !path.exists() {
            return Ok(HashMap::new());
        }
        let raw = std::fs::read(path)?;
        #[cfg(target_os = "windows")]
        let plain = dpapi::unprotect(&raw)?;
        #[cfg(not(target_os = "windows"))]
        let plain = raw;
        let map: HashMap<String, Vec<String>> = serde_json::from_slice(&plain)?;
        Ok(map)
    }

    fn write_vault_file(&self, map: &HashMap<String, Vec<String>>) -> Result<()> {
        if let Some(parent) = self.vault_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let plain = serde_json::to_vec(map)?;
        #[cfg(target_os = "windows")]
        let data = dpapi::protect(&plain)?;
        #[cfg(not(target_os = "windows"))]
        let data = plain;
        std::fs::write(&self.vault_path, data)
            .with_context(|| format!("Failed writing encrypted vault to {}", self.vault_path.display()))?;
        Ok(())
    }

    /// Saves one or more BYOK keys for a provider into the encrypted local Windows DPAPI vault.
    pub fn set_provider_keys(&self, provider_id: &str, keys: Vec<String>) -> Result<()> {
        let cleaned: Vec<String> = keys
            .into_iter()
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())
            .collect();
        if cleaned.is_empty() {
            return Err(anyhow!("At least one non-empty API key is required"));
        }

        let mut pools = self
            .pools
            .write()
            .map_err(|_| anyhow!("KeyVault lock poisoned"))?;
        pools.insert(provider_id.to_string(), cleaned);
        self.write_vault_file(&pools)?;
        Ok(())
    }

    /// Loads keys from the encrypted vault, falling back to standard environment variables.
    pub fn load_provider_keys(&self, provider_id: &str) -> Result<Vec<String>> {
        if let Ok(pools) = self.pools.read() {
            if let Some(cached) = pools.get(provider_id) {
                if !cached.is_empty() {
                    return Ok(cached.clone());
                }
            }
        }

        let env_var = match provider_id {
            "openai" => "OPENAI_API_KEY",
            "openai_live" => "OPENAI_LIVE_API_KEY",
            "anthropic" => "ANTHROPIC_API_KEY",
            "gemini" => "GEMINI_API_KEY",
            "gemini_live" => "GEMINI_LIVE_API_KEY",
            "groq" => "GROQ_API_KEY",
            "groq_live" => "GROQ_LIVE_API_KEY",
            "openrouter" => "OPENROUTER_API_KEY",
            _ => "",
        };
        if !env_var.is_empty() {
            if let Ok(val) = std::env::var(env_var) {
                if !val.trim().is_empty() {
                    return Ok(vec![val]);
                }
            }
        }

        Err(anyhow!(
            "No BYOK key found for provider '{provider_id}'. Add one in Settings or set {env_var}."
        ))
    }

    /// Round-robin key selector for multi-key rate-limit rotation.
    pub fn next_key(&self, provider_id: &str) -> Result<String> {
        let keys = self.load_provider_keys(provider_id)?;
        let idx = {
            let mut cursors = self.cursors.write().unwrap();
            let counter = cursors
                .entry(provider_id.to_string())
                .or_insert_with(|| AtomicUsize::new(0));
            counter.fetch_add(1, Ordering::Relaxed) % keys.len()
        };
        Ok(keys[idx].clone())
    }
}

impl Default for KeyVault {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_encrypted_keys_across_restarts() {
        let path = std::env::temp_dir().join("voice_os_test_vault.dpapi");
        let _ = std::fs::remove_file(&path);

        let v1 = KeyVault::at_path(path.clone());
        v1.set_provider_keys("gemini", vec!["key-alpha".into(), "key-beta".into()])
            .unwrap();

        // Reload fresh instance from disk to confirm real persistence.
        let v2 = KeyVault::at_path(path.clone());
        let loaded = v2.load_provider_keys("gemini").unwrap();
        assert_eq!(loaded, vec!["key-alpha", "key-beta"]);
        assert_eq!(v2.next_key("gemini").unwrap(), "key-alpha");
        assert_eq!(v2.next_key("gemini").unwrap(), "key-beta");

        let _ = std::fs::remove_file(&path);
    }
}
