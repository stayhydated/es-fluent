use anyhow::{Context as _, Result, bail};
use es_fluent_runner::RunnerMetadataStore;
use fs_err as fs;
use std::io::{ErrorKind, Write as _};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

const RUNNER_LOCK_FILE: &str = ".runner-lock";
const RUNNER_LOCK_TIMEOUT: Duration = Duration::from_secs(120);
const RUNNER_LOCK_POLL: Duration = Duration::from_millis(50);

/// Serializes inventory collection and FTL transactions in a workspace.
pub struct MonolithicRunnerLock {
    // The OS releases the lock when this file is closed.
    _file: std::fs::File,
}

pub fn acquire_monolithic_runner_lock(workspace_root: &Path) -> Result<MonolithicRunnerLock> {
    let temp_store = RunnerMetadataStore::temp_for_workspace(workspace_root);
    validate_runner_temp_dir(temp_store.base_dir())?;
    fs::create_dir_all(temp_store.base_dir()).context("Failed to create .es-fluent directory")?;

    let lock_path = temp_store.base_dir().join(RUNNER_LOCK_FILE);
    validate_runner_lock_path(&lock_path)?;
    let lock_file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .with_context(|| {
            format!(
                "Failed to open .es-fluent runner lock {}",
                lock_path.display()
            )
        })?;
    let start = Instant::now();

    loop {
        match lock_file.try_lock() {
            Ok(()) => {
                let lock = MonolithicRunnerLock { _file: lock_file };
                ensure_gitignore(temp_store.base_dir())?;
                return Ok(lock);
            },
            Err(std::fs::TryLockError::WouldBlock) => {
                if start.elapsed() >= RUNNER_LOCK_TIMEOUT {
                    bail!(
                        "Timed out waiting for .es-fluent runner lock: {}",
                        lock_path.display()
                    );
                }
                thread::sleep(RUNNER_LOCK_POLL);
            },
            Err(std::fs::TryLockError::Error(error)) => {
                return Err(error).with_context(|| {
                    format!(
                        "Failed to acquire .es-fluent runner lock {}",
                        lock_path.display()
                    )
                });
            },
        }
    }
}

fn ensure_gitignore(directory: &Path) -> Result<()> {
    let path = directory.join(".gitignore");
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(mut file) => file.write_all(include_bytes!("../../../templates/.gitignore.jinja"))?,
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {},
        Err(error) => return Err(error).context("create .es-fluent/.gitignore"),
    }
    Ok(())
}

fn validate_runner_lock_path(lock_path: &Path) -> Result<()> {
    match fs::symlink_metadata(lock_path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            bail!(
                ".es-fluent runner lock must be a regular file, not a symlink: {}",
                lock_path.display()
            );
        },
        Ok(metadata) if !metadata.is_file() => {
            bail!(
                ".es-fluent runner lock path is not a regular file: {}. Remove it after confirming no es-fluent command is running",
                lock_path.display()
            );
        },
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).with_context(|| {
            format!(
                "Failed to inspect .es-fluent runner lock {}",
                lock_path.display()
            )
        }),
    }
}

pub(super) fn validate_runner_temp_dir(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            bail!(
                ".es-fluent runner metadata path must be a real directory, not a symlink: {}",
                path.display()
            );
        },
        Ok(metadata) if !metadata.is_dir() => {
            bail!(
                ".es-fluent runner metadata path exists but is not a directory: {}",
                path.display()
            );
        },
        Ok(_) => {
            validate_runner_temp_dir_entries(path, path)?;
            validate_runner_artifact_paths(path)
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error)
            .with_context(|| format!("Failed to inspect .es-fluent path {}", path.display())),
    }
}

fn validate_runner_temp_dir_entries(dir: &Path, runner_root: &Path) -> Result<()> {
    for entry in fs::read_dir(dir)
        .with_context(|| format!("Failed to inspect .es-fluent directory {}", dir.display()))?
    {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            bail!(
                ".es-fluent runner metadata entries must not be symlinks: {}",
                path.display()
            );
        }
        if file_type.is_dir() && path != runner_root.join("target") {
            validate_runner_temp_dir_entries(&path, runner_root)?;
        }
    }

    Ok(())
}

fn validate_runner_artifact_paths(runner_root: &Path) -> Result<()> {
    let target_dir = runner_root.join("target");
    let debug_dir = target_dir.join("debug");
    for path in [
        target_dir,
        debug_dir.clone(),
        debug_dir.join(format!("es-fluent-runner{}", std::env::consts::EXE_SUFFIX)),
    ] {
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                bail!(
                    ".es-fluent runner artifact paths must not be symlinks: {}",
                    path.display()
                );
            },
            Ok(_) => {},
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {},
            Err(error) => {
                return Err(error).with_context(|| {
                    format!(
                        "Failed to inspect .es-fluent artifact path {}",
                        path.display()
                    )
                });
            },
        }
    }
    Ok(())
}
