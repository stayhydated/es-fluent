//! Cargo inventory collection and workspace metadata locking.

#[cfg(test)]
use anyhow::{Result, anyhow};
#[cfg(test)]
use camino::Utf8Path;
#[cfg(test)]
use std::path::Path;

#[cfg(test)]
mod config;
#[cfg(test)]
mod dep_info;
mod exec;
pub(super) mod inventory_export;
mod inventory_rustc;
mod lock;
#[cfg(test)]
mod monolithic;
#[cfg(test)]
mod profiles;

#[cfg(test)]
const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
fn utf8_path_string(path: &Path, context: &str) -> Result<String> {
    Utf8Path::from_path(path)
        .map(|path| path.as_str().to_string())
        .ok_or_else(|| anyhow!("{context} must be valid UTF-8: {}", path.display()))
}

/// Writes `contents` to `path` only when the file content differs.
///
/// Unchanged runner sources keep their modification time, so Cargo does not
/// relink the runner and dep-info staleness checks stay meaningful.
#[cfg(test)]
fn write_if_changed(path: &Path, contents: impl AsRef<[u8]>) -> std::io::Result<()> {
    let contents = contents.as_ref();
    if std::fs::read(path).is_ok_and(|existing| existing == contents) {
        return Ok(());
    }
    fs_err::write(path, contents)
}

#[cfg(test)]
pub use exec::{run_cargo, run_cargo_with_output};
pub use lock::{MonolithicRunnerLock, acquire_monolithic_runner_lock};
#[cfg(test)]
pub use monolithic::{prepare_monolithic_runner_crate, run_monolithic};

pub(crate) use inventory_rustc::run_if_requested as run_inventory_rustc_wrapper;
#[cfg(test)]
mod tests;
