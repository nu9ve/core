//! The file work of nu9ve-settings-v1: reading the layer files of an app (§1, §2.1) and writing one (§5).

use crate::{
    CONTRACT, Layer, LayerRead, MAX_FILE, MAX_VALUES, document_problem, entry_problem, layer_files,
    read_layer,
};
use nu9ve_fs::{LockMode, SyncMode, atomic_write_with, lock};
use serde_json::{Map, Value, json};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long a writer waits for another one.
const LOCK_TIMEOUT: Duration = Duration::from_secs(5);

/// §1: the layer files of `app` (and `profile_id`) under the folder, most specific first, as read. An absent
/// file reads as an empty layer without a problem.
pub fn read_layers(
    root: &Path,
    app: &str,
    profile_id: Option<&str>,
) -> Vec<(Layer, PathBuf, LayerRead)> {
    layer_files(app, profile_id)
        .into_iter()
        .map(|(layer, rel)| {
            let path = root.join(rel);
            let read = read_file(&path);
            (layer, path, read)
        })
        .collect()
}

fn read_file(path: &Path) -> LayerRead {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return LayerRead::default();
    };
    if !meta.file_type().is_file() {
        return LayerRead::default();
    }
    if meta.len() > MAX_FILE as u64 {
        return LayerRead {
            problem: Some("too_large"),
            ..LayerRead::default()
        };
    }
    read_bytes(path).map_or_else(|_| LayerRead::default(), |bytes| read_layer(&bytes))
}

/// Up to one byte over the limit, so a file that grew since its metadata still reads as `too_large`.
fn read_bytes(path: &Path) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_FILE as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Why a write did not happen.
#[derive(Debug)]
pub enum WriteError {
    /// An entry with a problem of §2.2, with its key.
    Entry {
        key: String,
        problem: &'static str,
    },
    /// The file there has a problem of §2.1 and is left as it is.
    File(&'static str),
    Io(io::Error),
}

impl std::fmt::Display for WriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Entry { key, problem } => write!(f, "{key}: {problem}"),
            Self::File(problem) => write!(f, "settings file: {problem}"),
            Self::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for WriteError {}

impl From<io::Error> for WriteError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// §5: sets `changes` in the layer file `rel` (from [`crate::layer_file`]) under the folder: a `null` removes the
/// entry. Takes `settings.lock`, rereads the file, keeps what it does not change and writes it atomically.
pub fn write(root: &Path, rel: &str, changes: &Map<String, Value>) -> Result<(), WriteError> {
    for (key, value) in changes {
        if let Some(problem) = entry_problem(key, value) {
            return Err(WriteError::Entry {
                key: key.clone(),
                problem,
            });
        }
    }
    let path = root.join(rel);
    create_private_dir(path.parent().unwrap_or(root))?;
    create_private_dir(root)?;
    let lock_file = open_private(&root.join("settings.lock"))?;
    lock(&lock_file, LockMode::Exclusive, LOCK_TIMEOUT)?;
    let mut doc = match fs::symlink_metadata(&path) {
        Ok(meta) if meta.file_type().is_file() => {
            let bytes = read_bytes(&path)?;
            if let Some(problem) = read_layer(&bytes).problem {
                return Err(WriteError::File(problem));
            }
            serde_json::from_slice::<Value>(&bytes).map_err(|_| WriteError::File("not_json"))?
        }
        Ok(_) => return Err(io::Error::other("the settings file is not a regular file").into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            json!({"contract": CONTRACT, "values": {}})
        }
        Err(error) => return Err(error.into()),
    };
    let values = doc["values"]
        .as_object_mut()
        .expect("checked by read_layer");
    for (key, value) in changes {
        if value.is_null() {
            values.remove(key);
        } else {
            values.insert(key.clone(), value.clone());
        }
    }
    if values.len() > MAX_VALUES {
        return Err(WriteError::File("too_many_values"));
    }
    debug_assert!(document_problem(&doc).is_none());
    let bytes = serde_json::to_vec_pretty(&doc).map_err(|e| io::Error::other(e.to_string()))?;
    if bytes.len() > MAX_FILE {
        return Err(WriteError::File("too_large"));
    }
    atomic_write_with(&path, &bytes, SyncMode::Plain).map_err(io::Error::from)?;
    set_private(&path)?;
    Ok(())
}

fn open_private(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).truncate(false).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

fn create_private_dir(dir: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir)
}

fn set_private(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}
