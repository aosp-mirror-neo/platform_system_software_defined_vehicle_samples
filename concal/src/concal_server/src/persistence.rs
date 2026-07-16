// Copyright (C) 2026 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use log::info;
use sdv_comms::id::ServiceFqin;
use serde::{Serialize, de::DeserializeOwned};
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};

const CONCAL_STATE_FILE_NAME: &str = "concal_state.json";

fn get_service_bundle_data_dir_path(fqin: ServiceFqin) -> PathBuf {
    PathBuf::from(format!(
        "/data/service_bundle_data/{}/{}",
        fqin.get_sdv_package_name(),
        fqin.get_service_bundle_name(),
    ))
}

/// Resolves the state file path for the given service FQIN and creates the file if it doesn't exist
pub fn resolve_or_create_state_file(fqin: ServiceFqin) -> Result<PathBuf, String> {
    let dir = get_service_bundle_data_dir_path(fqin);
    let path = dir.join(CONCAL_STATE_FILE_NAME);
    if !path.exists() {
        std::fs::File::create(&path)
            .map_err(|e| format!("Failed to create state file {:?}: {}", path, e))?;
        info!("Created empty state file {:?}", path);
    }
    Ok(path)
}

/// Loads a generic serializable value from the state file.
/// Returns Ok(None) if the file is empty.
#[cfg_attr(test, allow(dead_code))]
pub fn load_from_state_file<T>(path: &Path) -> Result<Option<T>, String>
where
    T: DeserializeOwned,
{
    if !path.exists() {
        return Err(format!("State file {:?} does not exist", path));
    }
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let metadata = file.metadata().map_err(|e| e.to_string())?;
    if metadata.len() == 0 {
        return Ok(None);
    }
    let data: T = serde_json::from_reader(file).map_err(|e| e.to_string())?;
    Ok(Some(data))
}

/// Saves a generic serializable value to the state file.
#[cfg_attr(test, allow(dead_code))]
pub fn save_to_state_file<T>(path: &Path, data: &T) -> Result<(), String>
where
    T: Serialize,
{
    let str_data = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;

    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;

    // Open the file with the O_SYNC flag to instruct the OS to flush data synchronously
    // to the underlying storage hardware on every write. This guarantees that when
    // write_all() successfully returns, the JSON state is fully persistent on disk.
    // This reduces the likelihood of data loss or file corruption (e.g., empty or
    // partially-written files)  if the device experiences a sudden reboot, crash, or
    // power loss immediately after.
    // It also safely eliminates the need to rely on external workarounds like
    // `adb shell sync` in our test scripts.
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .custom_flags(libc::O_SYNC)
        .open(path)
        .map_err(|e| e.to_string())?;

    file.write_all(str_data.as_bytes()).map_err(|e| e.to_string())?;
    Ok(())
}

/// Manages background disk persistence for the repository.
/// When dropped, it automatically closes the sender channel and joins the background writer thread.
struct BackgroundWriter<T> {
    sender: Option<Sender<T>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl<T> BackgroundWriter<T> {
    #[cfg_attr(test, allow(dead_code))]
    fn new(sender: Sender<T>, thread: std::thread::JoinHandle<()>) -> Self {
        BackgroundWriter { sender: Some(sender), thread: Some(thread) }
    }

    fn sender(&self) -> Option<&Sender<T>> {
        self.sender.as_ref()
    }
}

impl<T> Drop for BackgroundWriter<T> {
    fn drop(&mut self) {
        // Drop the sender first to close the channel and signal the background thread to exit
        // once it has finished processing any queued state updates.
        drop(self.sender.take());
        if let Some(thread) = self.thread.take() {
            if let Err(e) = thread.join() {
                log::error!("Failed to join background IO thread on drop: {:?}", e);
            }
        }
    }
}

/// A thread-safe repository that encapsulates in-memory state and background persistence.
pub struct Repository<T>
where
    T: Serialize + DeserializeOwned + Clone + Send + 'static,
{
    data: Arc<Mutex<T>>,
    /// Optional background disk writer.
    /// When set to `None`, the repository operates in in-memory-only mode (used for unit testing).
    disk_writer: Option<BackgroundWriter<T>>,
}

impl<T> Repository<T>
where
    T: Serialize + DeserializeOwned + Clone + Send + 'static,
{
    pub fn new(path: PathBuf, default_state: T) -> Result<Self, String> {
        #[cfg(test)]
        {
            // Store state in memory only for testing
            let _ = path;
            Ok(Repository { data: Arc::new(Mutex::new(default_state)), disk_writer: None })
        }

        #[cfg(not(test))]
        {
            Self::new_with_disk_storage(path, default_state)
        }
    }

    #[cfg_attr(test, allow(dead_code))]
    fn new_with_disk_storage(path: PathBuf, default_state: T) -> Result<Self, String> {
        let initial_state = if path.exists() {
            match load_from_state_file(&path) {
                Ok(Some(state)) => {
                    log::info!("Loaded state from {:?}", path);
                    state
                }
                Ok(None) => {
                    log::info!("State file {:?} is empty, using default", path);
                    default_state
                }
                Err(e) => {
                    return Err(format!("Failed to load state from {:?}: {}", path, e));
                }
            }
        } else {
            default_state
        };

        let data = Arc::new(Mutex::new(initial_state));
        let disk_writer = Some(Self::setup_disk_writer(path));

        Ok(Repository { data, disk_writer })
    }

    #[cfg_attr(test, allow(dead_code))]
    fn setup_disk_writer(path: PathBuf) -> BackgroundWriter<T> {
        let (tx, rx) = channel::<T>();
        let path_clone = path.clone();
        let handle = std::thread::spawn(move || {
            while let Ok(state) = rx.recv() {
                if let Err(e) = save_to_state_file(&path_clone, &state) {
                    log::error!("Failed to save state to {:?}: {}", path_clone, e);
                }
            }
        });
        BackgroundWriter::new(tx, handle)
    }

    /// Starts a transaction, returning a guard that allows reading and mutating the state.
    /// If the state is mutated, it will be automatically saved to disk in the background when the guard is dropped.
    pub fn transact(&self) -> TransactionGuard<'_, T> {
        TransactionGuard {
            guard: self.data.lock().unwrap(),
            io_sender: self.disk_writer.as_ref().and_then(|w| w.sender()),
            dirty: false,
        }
    }
}

/// A guard that allows access to the repository state and triggers a background write on drop if mutated.
pub struct TransactionGuard<'a, T>
where
    T: Serialize + DeserializeOwned + Clone + Send + 'static,
{
    guard: MutexGuard<'a, T>,
    io_sender: Option<&'a Sender<T>>,
    dirty: bool,
}

impl<'a, T> Deref for TransactionGuard<'a, T>
where
    T: Serialize + DeserializeOwned + Clone + Send + 'static,
{
    type Target = T;
    fn deref(&self) -> &Self::Target {
        &self.guard
    }
}

impl<'a, T> DerefMut for TransactionGuard<'a, T>
where
    T: Serialize + DeserializeOwned + Clone + Send + 'static,
{
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.dirty = true;
        &mut self.guard
    }
}

impl<'a, T> Drop for TransactionGuard<'a, T>
where
    T: Serialize + DeserializeOwned + Clone + Send + 'static,
{
    fn drop(&mut self) {
        if self.dirty {
            if let Some(sender) = self.io_sender {
                let copy = self.guard.clone();
                if let Err(e) = sender.send(copy) {
                    log::error!("Failed to send update to writer thread on drop: {}", e);
                }
            }
        }
    }
}
