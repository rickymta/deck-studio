//! Store of paired devices, persisted atomically to `devices.json`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use crate::crypto::{Key32, b64d_array, b64e, random_bytes};

const FILE_VERSION: u32 = 1;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedDevice {
    pub device_id: String,
    pub name: String,
    #[serde(with = "b64_key")]
    pub token: Key32,
    /// Unix milliseconds.
    pub paired_at: u64,
    pub last_seen: Option<u64>,
}

/// The token is a long-lived secret: it never appears in logs or panic messages.
impl std::fmt::Debug for PairedDevice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairedDevice")
            .field("device_id", &self.device_id)
            .field("name", &self.name)
            .field("token", &"<redacted>")
            .field("paired_at", &self.paired_at)
            .field("last_seen", &self.last_seen)
            .finish()
    }
}

#[derive(thiserror::Error, Debug)]
pub enum StoreError {
    #[error("cannot read/write {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{path} is corrupt: {reason}")]
    Corrupt { path: PathBuf, reason: String },
}

mod b64_key {
    use super::{Key32, b64d_array, b64e};
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(key: &Key32, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&b64e(key))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Key32, D::Error> {
        let text = String::deserialize(d)?;
        b64d_array::<32>(&text)
            .ok_or_else(|| serde::de::Error::custom("expected 32 bytes of base64url"))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileData {
    version: u32,
    agent_id: String,
    devices: Vec<PairedDevice>,
}

pub struct DeviceStore {
    path: Option<PathBuf>,
    inner: Mutex<FileData>,
}

fn new_agent_id() -> String {
    b64e(&random_bytes::<16>())
}

impl DeviceStore {
    /// Loads the store, creating it (with a fresh random agent id) if the file is missing.
    /// A corrupt file is reported and never overwritten.
    pub fn load_or_create(path: PathBuf) -> Result<Self, StoreError> {
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let corrupt = |reason: String| StoreError::Corrupt {
                    path: path.clone(),
                    reason,
                };
                let data: FileData =
                    serde_json::from_str(&text).map_err(|e| corrupt(e.to_string()))?;
                if data.version != FILE_VERSION {
                    return Err(corrupt(format!("unsupported version {}", data.version)));
                }
                if b64d_array::<16>(&data.agent_id).is_none() {
                    return Err(corrupt("agentId is not 16 bytes of base64url".into()));
                }
                Ok(Self {
                    path: Some(path),
                    inner: Mutex::new(data),
                })
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let data = FileData {
                    version: FILE_VERSION,
                    agent_id: new_agent_id(),
                    devices: Vec::new(),
                };
                write_atomic(&path, &data)?;
                Ok(Self {
                    path: Some(path),
                    inner: Mutex::new(data),
                })
            }
            Err(source) => Err(StoreError::Io { path, source }),
        }
    }

    /// A store that never touches the disk (for tests).
    pub fn in_memory() -> Self {
        Self {
            path: None,
            inner: Mutex::new(FileData {
                version: FILE_VERSION,
                agent_id: new_agent_id(),
                devices: Vec::new(),
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, FileData> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn agent_id(&self) -> String {
        self.lock().agent_id.clone()
    }

    pub fn get(&self, device_id: &str) -> Option<PairedDevice> {
        self.lock()
            .devices
            .iter()
            .find(|d| d.device_id == device_id)
            .cloned()
    }

    /// Devices ordered by `paired_at`.
    pub fn list(&self) -> Vec<PairedDevice> {
        let mut devices = self.lock().devices.clone();
        devices.sort_by_key(|d| d.paired_at);
        devices
    }

    /// Adds a device; pairing again with the same `device_id` replaces the old entry.
    pub fn upsert(&self, d: PairedDevice) -> Result<(), StoreError> {
        self.mutate(|data| {
            match data.devices.iter_mut().find(|x| x.device_id == d.device_id) {
                Some(slot) => *slot = d,
                None => data.devices.push(d),
            }
            true
        })
    }

    /// Returns whether a device was removed.
    pub fn remove(&self, device_id: &str) -> Result<bool, StoreError> {
        let mut removed = false;
        self.mutate(|data| {
            let before = data.devices.len();
            data.devices.retain(|d| d.device_id != device_id);
            removed = data.devices.len() != before;
            removed
        })?;
        Ok(removed)
    }

    /// Records the last time a device connected. Unknown ids are ignored.
    pub fn touch(&self, device_id: &str, now_ms: u64) -> Result<(), StoreError> {
        self.mutate(
            |data| match data.devices.iter_mut().find(|d| d.device_id == device_id) {
                Some(d) => {
                    d.last_seen = Some(now_ms);
                    true
                }
                None => false,
            },
        )
    }

    /// Mutates a copy, writes it, and only then swaps it into memory.
    fn mutate(&self, f: impl FnOnce(&mut FileData) -> bool) -> Result<(), StoreError> {
        let mut guard = self.lock();
        let mut copy = guard.clone();
        if !f(&mut copy) {
            return Ok(());
        }
        if let Some(path) = &self.path {
            write_atomic(path, &copy)?;
        }
        *guard = copy;
        Ok(())
    }
}

fn write_atomic(path: &Path, data: &FileData) -> Result<(), StoreError> {
    let io = |source| StoreError::Io {
        path: path.to_path_buf(),
        source,
    };
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(io)?;
    }
    let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);
    let json = serde_json::to_vec_pretty(data).map_err(|e| io(std::io::Error::other(e)))?;

    let result = (|| {
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        file.write_all(&json)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result.map_err(io)
}
