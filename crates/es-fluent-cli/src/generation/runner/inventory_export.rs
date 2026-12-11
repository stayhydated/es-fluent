//! Collects derive inventories from the workspace's Cargo library checks.

#[cfg(test)]
use super::exec::RunnerCrate;
use super::{exec::allow_compiler_warnings, inventory_rustc};
use crate::core::WorkspaceInfo;
use anyhow::{Context as _, Result, bail, ensure};
use cargo_metadata::{Artifact, BuildScript, Message, PackageId};
use es_fluent_runner::PackageName;
use es_fluent_shared::inventory::{self, ExportReceipt, InventoryType};
use es_fluent_shared::resource::INVENTORY_RUNNER_ENV;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead as _, BufReader, ErrorKind, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(in crate::generation) struct Snapshot {
    format: u32,
    pub(in crate::generation) packages: indexmap::IndexMap<PackageName, Vec<InventoryType>>,
}

#[derive(Default)]
enum CargoBuildCache {
    #[default]
    Reuse,
    Disposable,
}

enum CheckKind {
    CapturedWorkspace,
    #[cfg(test)]
    Workspace,
    #[cfg(test)]
    Runner(std::path::PathBuf),
}

#[cfg(not(test))]
pub(in crate::generation) fn collect_for_cli(
    workspace: &WorkspaceInfo,
    snapshot_path: &Path,
) -> Result<Snapshot> {
    let cache = if std::env::var_os("ES_FLUENT_DISPOSABLE_BUILD_CACHE").as_deref()
        == Some(std::ffi::OsStr::new("1"))
    {
        CargoBuildCache::Disposable
    } else {
        CargoBuildCache::default()
    };
    collect_with_wrapper(workspace, snapshot_path, &std::env::current_exe()?, cache)
}

fn collect_with_wrapper(
    workspace: &WorkspaceInfo,
    snapshot_path: &Path,
    wrapper: &Path,
    cache: CargoBuildCache,
) -> Result<Snapshot> {
    let mut command = workspace_check_command(workspace, None)?;
    inventory_rustc::configure(&mut command, wrapper);
    collect_checked(
        workspace,
        &mut command,
        snapshot_path,
        CheckKind::CapturedWorkspace,
        cache,
    )
}

#[cfg(test)]
fn read_snapshot(path: &Path, workspace: &WorkspaceInfo) -> Result<Snapshot> {
    let data = std::fs::read(path)?;
    let snapshot: Snapshot = serde_json::from_slice(&data)?;
    ensure!(
        snapshot.format == inventory::FORMAT,
        "unsupported inventory snapshot format"
    );
    ensure!(
        snapshot.packages.len() == workspace.crates.len()
            && workspace
                .crates
                .iter()
                .all(|krate| snapshot.packages.contains_key(&krate.name)),
        "inventory snapshot does not match the selected packages"
    );
    Ok(snapshot)
}

#[cfg(test)]
fn collect(
    workspace: &WorkspaceInfo,
    runner_dir: &Path,
    build_dir: &Path,
    snapshot_path: &Path,
) -> Result<Snapshot> {
    let mut command = cargo_command(runner_dir, build_dir);
    command.args([
        "check",
        "--bin",
        "es-fluent-runner",
        "--message-format=json",
    ]);
    collect_checked(
        workspace,
        &mut command,
        snapshot_path,
        CheckKind::Runner(runner_dir.to_path_buf()),
        CargoBuildCache::Reuse,
    )
}

#[cfg(test)]
fn collect_workspace(
    workspace: &WorkspaceInfo,
    snapshot_path: &Path,
    target: Option<&str>,
    cache: CargoBuildCache,
) -> Result<Snapshot> {
    let mut command = workspace_check_command(workspace, target)?;
    collect_checked(
        workspace,
        &mut command,
        snapshot_path,
        CheckKind::Workspace,
        cache,
    )
}

fn workspace_check_command(workspace: &WorkspaceInfo, target: Option<&str>) -> Result<Command> {
    ensure!(
        !workspace.crates.is_empty(),
        "no packages selected for inventory"
    );
    let mut command = Command::new("cargo");
    command
        .current_dir(&workspace.root_dir)
        .args(["check", "--lib", "--message-format=json"]);
    let cargo_home = crate::generation::cache::configured_cargo_home();
    let inputs = crate::generation::cache::cargo_inputs(&workspace.root_dir, cargo_home);
    if inputs.lockfile_paths.iter().any(|path| path.is_file()) {
        command.arg("--locked");
    }
    configure_inventory_command(&mut command);
    for krate in &workspace.crates {
        command.args(["-p", krate.name.as_str()]);
        for feature in &krate.fluent_features {
            command
                .arg("--features")
                .arg(format!("{}/{feature}", krate.name));
        }
    }
    if let Some(target) = target {
        command.args(["--target", target]);
    }
    Ok(command)
}

fn collect_checked(
    workspace: &WorkspaceInfo,
    command: &mut Command,
    snapshot_path: &Path,
    kind: CheckKind,
    cache: CargoBuildCache,
) -> Result<Snapshot> {
    let snapshot_dir = snapshot_path
        .parent()
        .context("inventory snapshot directory")?;
    let attempt = tempfile::Builder::new()
        .prefix("es-fluent-inventory-")
        .tempdir()
        .context("create inventory staging directory")?;
    let export_dir = attempt.path().canonicalize()?;
    let collection = export_dir
        .to_str()
        .context("inventory directory must be UTF-8")?;
    command
        .env(inventory::COLLECTION_ENV, collection)
        .env(inventory::EXPORT_DIR_ENV, &export_dir);
    if matches!(cache, CargoBuildCache::Disposable) {
        let build_dir = export_dir.join("cargo");
        command
            .arg("--target-dir")
            .arg(&build_dir)
            .env("CARGO_TARGET_DIR", &build_dir)
            .env("CARGO_BUILD_BUILD_DIR", &build_dir)
            .env("CARGO_INCREMENTAL", "0");
    }

    let result = run_check(workspace, command, kind, collection);
    let cleanup = attempt
        .close()
        .context("remove inventory staging directory");
    let snapshot = result?;
    cleanup?;
    let bytes = serde_json::to_vec(&snapshot)?;
    match std::fs::read(snapshot_path) {
        Ok(previous) if previous == bytes => return Ok(snapshot),
        Ok(_) => {},
        Err(error) if error.kind() == ErrorKind::NotFound => {},
        Err(error) => return Err(error).context("read existing inventory snapshot"),
    }
    let mut staged =
        tempfile::NamedTempFile::new_in(snapshot_dir).context("stage inventory snapshot")?;
    staged.write_all(&bytes)?;
    staged.flush()?;
    staged
        .persist(snapshot_path)
        .context("replace inventory snapshot")?;
    Ok(snapshot)
}

fn run_check(
    workspace: &WorkspaceInfo,
    command: &mut Command,
    kind: CheckKind,
    collection: &str,
) -> Result<Snapshot> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("start cargo check for inventory")?;
    let stdout = child.stdout.take().expect("Cargo stdout is piped");
    let mut artifacts = Vec::new();
    let mut scripts = BTreeMap::new();
    let mut diagnostics = String::new();
    let (output, messages) = std::thread::scope(|scope| -> Result<_> {
        // Drain stderr and reap Cargo even if reading the JSON stream fails.
        let wait = scope.spawn(move || child.wait_with_output());
        let messages = Message::parse_stream(BufReader::new(stdout)).try_for_each(|message| {
            match message? {
                Message::CompilerArtifact(artifact) => artifacts.push(artifact),
                Message::BuildScriptExecuted(script) if export_path(&script).is_some() => {
                    scripts
                        .entry(script.package_id.clone())
                        .or_insert_with(Vec::new)
                        .push(script);
                },
                Message::CompilerMessage(message) => {
                    if let Some(rendered) = message.message.rendered {
                        diagnostics.push_str(&rendered);
                    }
                },
                _ => {},
            }
            Ok::<(), std::io::Error>(())
        });
        let output = wait
            .join()
            .map_err(|_| anyhow::anyhow!("waiting for Cargo panicked"))?
            .context("wait for cargo check")?;
        Ok((output, messages))
    })?;
    ensure!(
        output.status.success(),
        "cargo check failed while collecting inventory: {diagnostics}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    messages.context("read Cargo inventory messages")?;

    #[cfg(test)]
    if let CheckKind::Runner(ref runner_dir) = kind {
        let runner_manifest = runner_dir.join("Cargo.toml");
        ensure!(
            artifacts.iter().any(|artifact| {
                paths_match(artifact.manifest_path.as_std_path(), &runner_manifest)
                    && artifact.target.name == "es-fluent-runner"
                    && artifact.executable.is_none()
            }),
            "Cargo did not report a check-only runner target"
        );
    }
    let captured = matches!(kind, CheckKind::CapturedWorkspace);
    let producer_found = if captured {
        validate_producers(&artifacts)?
    } else {
        true
    };
    assemble(
        workspace,
        collection,
        &artifacts,
        &scripts,
        captured,
        producer_found,
    )
}

#[cfg(test)]
fn cargo_command(runner_dir: &Path, build_dir: &Path) -> Command {
    let runner = RunnerCrate::new(runner_dir);
    let mut command = runner.cargo_command();
    command
        .env("CARGO_TARGET_DIR", build_dir)
        .env("CARGO_BUILD_BUILD_DIR", build_dir);
    configure_inventory_command(&mut command);
    command
}

fn configure_inventory_command(command: &mut Command) {
    // A compiler wrapper can return cached metadata without replaying the derive export.
    command
        .env("RUSTC_WRAPPER", "")
        .env("RUSTC_WORKSPACE_WRAPPER", "")
        .env(INVENTORY_RUNNER_ENV, "1");
    allow_compiler_warnings(command);
}

fn assemble(
    workspace: &WorkspaceInfo,
    collection: &str,
    artifacts: &[Artifact],
    scripts: &BTreeMap<PackageId, Vec<BuildScript>>,
    captured: bool,
    producer_found: bool,
) -> Result<Snapshot> {
    let mut packages = indexmap::IndexMap::new();
    for krate in &workspace.crates {
        let target = krate
            .library_target_path
            .as_ref()
            .with_context(|| format!("{} has no library to check", krate.name))?;
        let manifest = krate.manifest_dir.join("Cargo.toml");
        let mut matching = artifacts.iter().filter(|artifact| {
            paths_match(artifact.manifest_path.as_std_path(), &manifest)
                && paths_match(artifact.target.src_path.as_std_path(), target.as_ref())
                && (!captured || metadata_artifact(artifact))
        });
        let artifact = matching
            .next()
            .with_context(|| format!("missing checked library for {}", krate.name))?;
        ensure!(
            matching.next().is_none(),
            "ambiguous checked library for {}",
            krate.name
        );
        if !producer_found {
            packages.insert(krate.name.clone(), Vec::new());
            continue;
        }
        ensure!(
            !artifact.fresh,
            "Cargo skipped inventory collection for {}",
            krate.name
        );

        let mut exports = scripts
            .get(&artifact.package_id)
            .into_iter()
            .flatten()
            .filter_map(export_path)
            .filter(|path| !captured || inventory_rustc::checked_export(path).is_file());
        let export = exports.next().with_context(|| {
            format!("read inventory for {}: missing checked export", krate.name)
        })?;
        ensure!(
            exports.next().is_none(),
            "ambiguous inventory export for {}",
            krate.name
        );
        let expected = ExportReceipt {
            format: inventory::FORMAT,
            collection: collection.to_string(),
            package: krate.name.to_string(),
            manifest_dir: krate.manifest_dir.to_path_buf(),
        };
        ensure!(
            export.parent() == Some(Path::new(collection)),
            "inventory export for {} is outside the current collection",
            krate.name
        );
        let records = read_export(export, &expected).with_context(|| {
            format!(
                "read inventory for {} from {}",
                krate.name,
                export.display()
            )
        })?;
        if captured {
            use es_fluent_shared::namespace::NamespaceRule;
            for item in &records {
                ensure!(
                    item.namespace
                        .as_ref()
                        .is_none_or(|rule| matches!(rule, NamespaceRule::Literal(_))),
                    "crate '{}': '{}' uses a source-based namespace; set a fixed namespace matching its existing FTL file or move its entries to the domain's base file",
                    krate.name,
                    item.name,
                );
            }
        }
        ensure!(
            packages.insert(krate.name.clone(), records).is_none(),
            "duplicate selected package {}",
            krate.name,
        );
    }

    Ok(Snapshot {
        format: inventory::FORMAT,
        packages,
    })
}

fn export_path(script: &BuildScript) -> Option<&Path> {
    script
        .env
        .iter()
        .find_map(|(name, path)| (name == inventory::EXPORT_ENV).then_some(Path::new(path)))
}

fn metadata_artifact(artifact: &Artifact) -> bool {
    artifact.executable.is_none()
        && !artifact.filenames.is_empty()
        && artifact
            .filenames
            .iter()
            .all(|path| path.extension() == Some("rmeta"))
}

fn paths_match(left: &Path, right: &Path) -> bool {
    use crate::utils::paths::normalize_windows_verbatim_path;
    left == right
        || cfg!(windows)
            && normalize_windows_verbatim_path(left) == normalize_windows_verbatim_path(right)
}

fn validate_producers(artifacts: &[Artifact]) -> Result<bool> {
    const TARGETS: [&str; 3] = ["es_fluent", "es_fluent_derive", "es_fluent_build"];
    const PACKAGES: [&str; 3] = ["es-fluent", "es-fluent-derive", "es-fluent-build"];
    let manifests = artifacts
        .iter()
        .filter(|artifact| TARGETS.contains(&artifact.target.name.as_str()))
        .map(|artifact| &artifact.manifest_path)
        .collect::<BTreeSet<_>>();
    let mut found = false;
    for path in manifests {
        let manifest = cargo_manifest::Manifest::from_path(path)
            .with_context(|| format!("read inventory producer manifest {path}"))?;
        let Some(package) = manifest
            .package
            .filter(|package| PACKAGES.contains(&package.name.as_str()))
        else {
            continue;
        };
        found = true;
        let format = package.metadata.as_ref().and_then(|value| {
            value
                .get("es-fluent")?
                .get("inventory-format")?
                .as_integer()
        });
        if format != Some(i64::from(inventory::FORMAT)) {
            bail!(
                "unsupported inventory producer '{}' at {path}; update to inventory format {}",
                package.name,
                inventory::FORMAT
            );
        }
    }
    Ok(found)
}

fn read_export(path: &Path, expected: &ExportReceipt) -> Result<Vec<InventoryType>> {
    let mut lines = BufReader::new(std::fs::File::open(path)?).lines();
    let header = lines
        .next()
        .transpose()?
        .context("missing inventory receipt")?;
    let mut actual: ExportReceipt = serde_json::from_str(&header)?;
    if paths_match(&actual.manifest_dir, &expected.manifest_dir) {
        actual.manifest_dir.clone_from(&expected.manifest_dir);
    }
    ensure!(
        &actual == expected,
        "inventory receipt does not match the current collection"
    );
    lines
        .map(|line| Ok(serde_json::from_str(&line?)?))
        .collect()
}

#[cfg(test)]
mod tests;
