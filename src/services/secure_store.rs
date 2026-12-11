use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::models::AiProvider;

const VAULT_MAGIC: &[u8; 9] = b"PRISMSEC\x01";

/// Application-specific 32-byte entropy mixed into Windows DPAPI `CryptProtectData`.
/// Together with the OS user credential binding from DPAPI, files stored in `secrets.enc`
/// cannot be decrypted on another Windows account/machine or by external tools that lack
/// Prism's app entropy.
const PRISM_DPAPI_ENTROPY: [u8; 32] = [
    0x50, 0x72, 0x69, 0x73, 0x6d, 0x4c, 0x6f, 0x63,
    0x61, 0x6c, 0x56, 0x61, 0x75, 0x6c, 0x74, 0x2d,
    0x9b, 0x4e, 0xd2, 0x17, 0x83, 0xf1, 0x2c, 0x6a,
    0xe5, 0x39, 0xa8, 0x04, 0x7d, 0xc3, 0x51, 0xb9,
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SecretVault {
    #[serde(default)]
    pub gemini_api_key: Option<String>,
    #[serde(default)]
    pub extra_secrets: BTreeMap<String, String>,
}

pub struct SecureStore {
    path: PathBuf,
}

impl SecureStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn load_vault(&self) -> Result<SecretVault> {
        if !self.path.exists() {
            return Ok(SecretVault::default());
        }
        let raw = fs::read(&self.path)
            .with_context(|| format!("failed to read encrypted vault {}", self.path.display()))?;
        if raw.len() <= VAULT_MAGIC.len() || !raw.starts_with(VAULT_MAGIC) {
            bail!("encrypted secret vault header is invalid or corrupted");
        }
        let mut plaintext = unprotect_bytes(&raw[VAULT_MAGIC.len()..])?;
        let parsed = serde_json::from_slice::<SecretVault>(&plaintext)
            .context("failed to decode decrypted secret vault");
        zeroize_bytes(&mut plaintext);
        parsed
    }

    pub fn save_vault(&self, vault: &SecretVault) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut plaintext = serde_json::to_vec(vault)?;
        let cipher_res = protect_bytes(&plaintext);
        zeroize_bytes(&mut plaintext);
        let cipher = cipher_res?;

        let mut payload = Vec::with_capacity(VAULT_MAGIC.len() + cipher.len());
        payload.extend_from_slice(VAULT_MAGIC);
        payload.extend_from_slice(&cipher);

        let tmp_path = self.path.with_extension("enc.tmp");
        fs::write(&tmp_path, &payload)
            .with_context(|| format!("failed to write encrypted vault {}", tmp_path.display()))?;
        if self.path.exists() {
            let _ = fs::remove_file(&self.path);
        }
        fs::rename(&tmp_path, &self.path)
            .with_context(|| format!("failed to finalize encrypted vault {}", self.path.display()))?;
        Ok(())
    }

    pub fn get_api_key(&self, provider: AiProvider) -> Result<Option<String>> {
        let vault = self.load_vault()?;
        let from_map = vault
            .extra_secrets
            .get(provider.id())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if from_map.is_some() {
            return Ok(from_map);
        }
        if provider == AiProvider::Gemini {
            return Ok(vault
                .gemini_api_key
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()));
        }
        Ok(None)
    }

    pub fn set_api_key(&self, provider: AiProvider, key: Option<&str>) -> Result<()> {
        let mut vault = match self.load_vault() {
            Ok(v) => v,
            Err(_) if !self.path.exists() => SecretVault::default(),
            Err(e) => return Err(e),
        };
        let normalized = key
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty());
        match &normalized {
            Some(val) => {
                vault
                    .extra_secrets
                    .insert(provider.id().to_string(), val.clone());
            }
            None => {
                vault.extra_secrets.remove(provider.id());
            }
        }
        if provider == AiProvider::Gemini {
            vault.gemini_api_key = normalized;
        }
        self.save_vault(&vault)
    }

    pub fn has_api_key(&self, provider: AiProvider) -> bool {
        self.get_api_key(provider)
            .map(|k| k.is_some())
            .unwrap_or(false)
    }

    pub fn load_all_provider_keys(&self) -> BTreeMap<AiProvider, String> {
        let mut out = BTreeMap::new();
        let Ok(vault) = self.load_vault() else {
            return out;
        };
        for provider in AiProvider::all() {
            let val = vault
                .extra_secrets
                .get(provider.id())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    if provider == AiProvider::Gemini {
                        vault
                            .gemini_api_key
                            .as_ref()
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                    } else {
                        None
                    }
                });
            if let Some(k) = val {
                out.insert(provider, k);
            }
        }
        out
    }

    #[allow(dead_code)]
    pub fn get_gemini_api_key(&self) -> Result<Option<String>> {
        self.get_api_key(AiProvider::Gemini)
    }

    #[allow(dead_code)]
    pub fn set_gemini_api_key(&self, key: Option<&str>) -> Result<()> {
        self.set_api_key(AiProvider::Gemini, key)
    }

    #[allow(dead_code)]
    pub fn has_gemini_api_key(&self) -> bool {
        self.has_api_key(AiProvider::Gemini)
    }
}

fn zeroize_bytes(bytes: &mut Vec<u8>) {
    for b in bytes.iter_mut() {
        // Volatile write so the compiler cannot elide clearing sensitive plaintext buffers.
        unsafe { std::ptr::write_volatile(b, 0) };
    }
    bytes.clear();
}

#[cfg(target_os = "windows")]
mod dpapi {
    use super::*;
    use std::ffi::c_void;
    use std::ptr;

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[repr(C)]
    pub struct DataBlob {
        pub cb_data: u32,
        pub pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    pub fn protect_with_entropy(plaintext: &[u8], entropy: Option<&[u8]>) -> Result<Vec<u8>> {
        let mut input = plaintext.to_vec();
        let data_in = DataBlob {
            cb_data: u32::try_from(input.len()).context("secret payload exceeds 4 GiB")?,
            pb_data: if input.is_empty() {
                ptr::null_mut()
            } else {
                input.as_mut_ptr()
            },
        };
        let mut entropy_buf = entropy.map(|e| e.to_vec()).unwrap_or_default();
        let entropy_blob = DataBlob {
            cb_data: entropy_buf.len() as u32,
            pb_data: if entropy_buf.is_empty() {
                ptr::null_mut()
            } else {
                entropy_buf.as_mut_ptr()
            },
        };
        let mut data_out = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let descr: [u16; 12] = [
            b'P' as u16, b'r' as u16, b'i' as u16, b's' as u16, b'm' as u16, b' ' as u16,
            b'V' as u16, b'a' as u16, b'u' as u16, b'l' as u16, b't' as u16, 0,
        ];

        let ok = unsafe {
            CryptProtectData(
                &data_in,
                descr.as_ptr(),
                if entropy.is_some() { &entropy_blob } else { ptr::null() },
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut data_out,
            )
        };
        zeroize_bytes(&mut input);
        zeroize_bytes(&mut entropy_buf);

        if ok == 0 {
            bail!(
                "Windows DPAPI encryption failed: {}",
                std::io::Error::last_os_error()
            );
        }

        let out = if data_out.pb_data.is_null() || data_out.cb_data == 0 {
            Vec::new()
        } else {
            unsafe {
                std::slice::from_raw_parts(data_out.pb_data, data_out.cb_data as usize).to_vec()
            }
        };
        if !data_out.pb_data.is_null() {
            unsafe {
                LocalFree(data_out.pb_data as *mut c_void);
            }
        }
        Ok(out)
    }

    pub fn unprotect_with_entropy(ciphertext: &[u8], entropy: Option<&[u8]>) -> Result<Vec<u8>> {
        let mut input = ciphertext.to_vec();
        let data_in = DataBlob {
            cb_data: u32::try_from(input.len()).context("encrypted payload exceeds 4 GiB")?,
            pb_data: if input.is_empty() {
                ptr::null_mut()
            } else {
                input.as_mut_ptr()
            },
        };
        let mut entropy_buf = entropy.map(|e| e.to_vec()).unwrap_or_default();
        let entropy_blob = DataBlob {
            cb_data: entropy_buf.len() as u32,
            pb_data: if entropy_buf.is_empty() {
                ptr::null_mut()
            } else {
                entropy_buf.as_mut_ptr()
            },
        };
        let mut data_out = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };

        let ok = unsafe {
            CryptUnprotectData(
                &data_in,
                ptr::null_mut(),
                if entropy.is_some() { &entropy_blob } else { ptr::null() },
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut data_out,
            )
        };
        zeroize_bytes(&mut entropy_buf);

        if ok == 0 {
            bail!(
                "Windows DPAPI decryption failed: {}",
                std::io::Error::last_os_error()
            );
        }

        let out = if data_out.pb_data.is_null() || data_out.cb_data == 0 {
            Vec::new()
        } else {
            unsafe {
                std::slice::from_raw_parts(data_out.pb_data, data_out.cb_data as usize).to_vec()
            }
        };
        if !data_out.pb_data.is_null() {
            unsafe {
                for b in std::slice::from_raw_parts_mut(data_out.pb_data, data_out.cb_data as usize)
                {
                    std::ptr::write_volatile(b, 0);
                }
                LocalFree(data_out.pb_data as *mut c_void);
            }
        }
        Ok(out)
    }
}

#[cfg(target_os = "windows")]
pub fn protect_bytes(plaintext: &[u8]) -> Result<Vec<u8>> {
    dpapi::protect_with_entropy(plaintext, Some(&PRISM_DPAPI_ENTROPY))
}

#[cfg(target_os = "windows")]
pub fn unprotect_bytes(ciphertext: &[u8]) -> Result<Vec<u8>> {
    dpapi::unprotect_with_entropy(ciphertext, Some(&PRISM_DPAPI_ENTROPY))
}

#[cfg(not(target_os = "windows"))]
pub fn protect_bytes(_plaintext: &[u8]) -> Result<Vec<u8>> {
    bail!("Encrypted secret vault requires Windows DPAPI on this platform")
}

#[cfg(not(target_os = "windows"))]
pub fn unprotect_bytes(_ciphertext: &[u8]) -> Result<Vec<u8>> {
    bail!("Encrypted secret vault requires Windows DPAPI on this platform")
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn encrypt_decrypt_round_trip() {
        let secret = b"AIzaSyDummySecretKeyForPrismTest_123456";
        let encrypted = protect_bytes(secret).unwrap();
        let decrypted = unprotect_bytes(&encrypted).unwrap();
        assert_eq!(decrypted, secret);
    }

    #[test]
    fn ciphertext_hides_plaintext_and_is_salted() {
        let secret = b"AIzaSyUniqueSubstrTestKey_987654";
        let enc1 = protect_bytes(secret).unwrap();
        let enc2 = protect_bytes(secret).unwrap();

        assert_ne!(enc1, enc2);
        assert!(
            !enc1.windows(secret.len()).any(|w| w == secret),
            "plaintext secret must never appear inside DPAPI ciphertext"
        );
    }

    #[test]
    fn tampered_ciphertext_fails_decryption() {
        let secret = b"AIzaSyTamperCheckKey_000111";
        let mut encrypted = protect_bytes(secret).unwrap();
        let mid = encrypted.len() / 2;
        encrypted[mid] ^= 0x5A;
        assert!(unprotect_bytes(&encrypted).is_err());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn wrong_or_missing_entropy_cannot_decrypt() {
        let secret = b"AIzaSyEntropyBoundKey_222333";
        let encrypted = protect_bytes(secret).unwrap();

        assert!(dpapi::unprotect_with_entropy(&encrypted, None).is_err());
        let wrong_entropy = [0xAAu8; 32];
        assert!(dpapi::unprotect_with_entropy(&encrypted, Some(&wrong_entropy)).is_err());
    }

    #[test]
    fn file_vault_save_load_clear_hides_key_on_disk() {
        let tmp = std::env::temp_dir().join(format!("prism_sec_test_{}", Uuid::new_v4()));
        fs::create_dir_all(&tmp).unwrap();
        let vault_path = tmp.join("secrets.enc");
        let store = SecureStore::new(vault_path.clone());

        assert_eq!(store.get_gemini_api_key().unwrap(), None);
        assert!(!store.has_gemini_api_key());

        let api_key = "AIzaSyPrismEncryptedVaultCheck_XYZ789";
        store.set_gemini_api_key(Some(api_key)).unwrap();

        assert!(store.has_gemini_api_key());
        assert_eq!(store.get_gemini_api_key().unwrap().as_deref(), Some(api_key));

        let on_disk = fs::read(&vault_path).unwrap();
        assert!(on_disk.starts_with(VAULT_MAGIC));
        assert!(
            !on_disk.windows(api_key.len()).any(|w| w == api_key.as_bytes()),
            "secrets.enc must never contain plaintext API key bytes"
        );

        store.set_gemini_api_key(None).unwrap();
        assert!(!store.has_gemini_api_key());
        assert_eq!(store.get_gemini_api_key().unwrap(), None);

        let _ = fs::remove_dir_all(tmp);
    }

    #[test]
    fn provider_keys_stored_independently_and_encrypted() {
        let tmp = std::env::temp_dir().join(format!("prism_sec_multi_{}", Uuid::new_v4()));
        fs::create_dir_all(&tmp).unwrap();
        let vault_path = tmp.join("secrets.enc");
        let store = SecureStore::new(vault_path.clone());

        store
            .set_api_key(AiProvider::Gemini, Some("gem_secret_1"))
            .unwrap();
        store
            .set_api_key(AiProvider::OpenAiCompatible, Some("sk-openai-secret-2"))
            .unwrap();
        store
            .set_api_key(AiProvider::Anthropic, Some("sk-ant-secret-3"))
            .unwrap();

        let keys = store.load_all_provider_keys();
        assert_eq!(keys.get(&AiProvider::Gemini).map(String::as_str), Some("gem_secret_1"));
        assert_eq!(
            keys.get(&AiProvider::OpenAiCompatible).map(String::as_str),
            Some("sk-openai-secret-2")
        );
        assert_eq!(keys.get(&AiProvider::Anthropic).map(String::as_str), Some("sk-ant-secret-3"));
        assert!(!keys.contains_key(&AiProvider::Ollama));

        store.set_api_key(AiProvider::OpenAiCompatible, None).unwrap();
        assert_eq!(store.get_api_key(AiProvider::OpenAiCompatible).unwrap(), None);
        assert_eq!(
            store.get_api_key(AiProvider::Anthropic).unwrap().as_deref(),
            Some("sk-ant-secret-3")
        );

        let _ = fs::remove_dir_all(tmp);
    }
}
