use anyhow::{Context as _, Result};
use es_fluent_shared::inventory;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

const WRAPPER_ENV: &str = "ES_FLUENT_INVENTORY_RUSTC_WRAPPER";

pub(super) fn configure(command: &mut Command, wrapper: &Path) {
    command.env("RUSTC_WRAPPER", wrapper).env(WRAPPER_ENV, "1");
}

pub(super) fn checked_export(export: &Path) -> PathBuf {
    export.with_extension("checked")
}

pub(crate) fn run_if_requested() -> Option<Result<i32>> {
    (std::env::var_os(WRAPPER_ENV).as_deref() == Some(OsStr::new("1"))).then(run)
}

fn run() -> Result<i32> {
    let mut args = std::env::args_os().skip(1);
    let compiler = args
        .next()
        .context("missing compiler for inventory wrapper")?;
    let args = args.collect::<Vec<_>>();
    let capture = std::env::var_os("CARGO_PRIMARY_PACKAGE").is_some() && metadata_only(&args);
    let export = if capture {
        std::env::var_os(inventory::EXPORT_ENV)
    } else {
        None
    };
    let mut rustc = Command::new(compiler);
    rustc.args(&args);
    if let Some(export) = &export {
        let collection = std::env::var_os(inventory::EXPORT_DIR_ENV)
            .context("missing inventory export directory")?;
        anyhow::ensure!(
            Path::new(export).parent() == Some(Path::new(&collection)),
            "checked inventory export is outside the current collection"
        );
    } else {
        // Cargo can give a host build and an application check the same build-script output.
        rustc.env_remove(inventory::EXPORT_ENV);
    }
    let status = rustc
        .status()
        .context("run rustc for inventory collection")?;

    if status.success()
        && let Some(export) = export
    {
        let path = Path::new(&export);
        std::fs::write(checked_export(path), [])
            .with_context(|| format!("record checked inventory unit for {}", path.display()))?;
    }

    Ok(status.code().unwrap_or(1))
}

fn metadata_only(args: &[OsString]) -> bool {
    let emit = args
        .windows(2)
        .find_map(|pair| pair[1].to_str().filter(|_| pair[0] == "--emit"))
        .or_else(|| {
            args.iter()
                .find_map(|arg| arg.to_str()?.strip_prefix("--emit="))
        });
    let Some(emit) = emit else {
        return false;
    };
    let mut kinds = emit
        .split(',')
        .map(|output| output.split('=').next().unwrap_or(output));
    kinds.clone().any(|kind| kind == "metadata") && !kinds.any(|kind| kind == "link")
}
