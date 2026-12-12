use super::CLI_VERSION;
use super::config::TempCrateConfig;
use super::exec::RunnerCrate;
use super::lock::validate_runner_temp_dir;
use crate::core::WorkspaceInfo;
use crate::generation::templates::{
    GitignoreTemplate, MonolithicCrateDep, MonolithicMainRsTemplate,
};
use anyhow::{Context as _, Result, bail};
use askama::Template as _;
use cargo_manifest::{
    Dependency, DependencyDetail, Edition, Manifest, MaybeInherited, Package, Product, Publish,
    Workspace,
};
use es_fluent_runner::{RunnerMetadataStore, RunnerRequest};
use fs_err as fs;
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;
use toml::{Value, map::Map as TomlMap};

pub(super) struct MonolithicRunner<'a> {
    pub(super) workspace: &'a WorkspaceInfo,
    pub(super) temp_store: RunnerMetadataStore,
    pub(super) binary_path: PathBuf,
}

impl<'a> MonolithicRunner<'a> {
    pub(super) fn new(workspace: &'a WorkspaceInfo) -> Self {
        Self {
            workspace,
            temp_store: RunnerMetadataStore::temp_for_workspace(&workspace.root_dir),
            binary_path: get_monolithic_binary_path(workspace),
        }
    }

    /// Hashes the inputs the runner cache tracks, or returns `None` when a
    /// crate's inputs cannot be hashed.
    pub(super) fn current_inputs(&self) -> Option<RunnerInputs> {
        let mut crate_hashes = indexmap::IndexMap::new();
        for krate in &self.workspace.crates {
            if krate.src_dir.exists() {
                let hash = crate::generation::cache::compute_crate_inputs_hash(
                    &krate.manifest_dir,
                    &krate.src_dir,
                    Some(&krate.i18n_config_path),
                    krate.custom_build_target_path.as_deref(),
                )?;
                crate_hashes.insert(krate.name.clone(), hash);
            }
        }
        Some(RunnerInputs {
            workspace_inputs_hash: crate::generation::cache::compute_workspace_inputs_hash(
                &self.workspace.root_dir,
            ),
            crate_hashes,
        })
    }

    #[cfg(test)]
    pub(super) fn is_stale(&self) -> bool {
        self.current_inputs()
            .is_none_or(|inputs| self.is_stale_for(&inputs))
    }

    fn is_stale_for(&self, inputs: &RunnerInputs) -> bool {
        use crate::generation::cache::RunnerCache;

        let runner_mtime = match fs::metadata(&self.binary_path).and_then(|m| m.modified()) {
            Ok(t) => t,
            Err(_) => return true,
        };
        let Some(cache) = RunnerCache::load(self.temp_store.base_dir()) else {
            return true;
        };

        cache.cli_version != CLI_VERSION
            || cache.runner_protocol_version != es_fluent_runner::RUNNER_PROTOCOL_VERSION
            || cache.workspace_inputs_hash != inputs.workspace_inputs_hash
            || cache.runner_mtime != mtime_secs(runner_mtime)
            || cache.crate_hashes != inputs.crate_hashes
            || super::dep_info::inputs_changed_since(
                &super::dep_info::dep_info_path(&self.binary_path),
                cache.build_started_at.unwrap_or(runner_mtime),
            )
    }
}

/// Content hashes of the inputs the runner cache tracks.
pub(super) struct RunnerInputs {
    workspace_inputs_hash: String,
    crate_hashes: indexmap::IndexMap<es_fluent_runner::PackageName, String>,
}

fn mtime_secs(time: std::time::SystemTime) -> u64 {
    time.duration_since(std::time::SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Prepare the monolithic runner crate at workspace root that links all workspace crates.
pub fn prepare_monolithic_runner_crate(workspace: &WorkspaceInfo) -> Result<PathBuf> {
    let temp_store = RunnerMetadataStore::temp_for_workspace(&workspace.root_dir);
    let src_dir = temp_store.base_dir().join("src");
    let runner_crate = RunnerCrate::new(temp_store.base_dir());

    validate_runner_temp_dir(temp_store.base_dir())?;
    fs::create_dir_all(&src_dir).context("Failed to create .es-fluent directory")?;

    super::write_if_changed(
        &temp_store.base_dir().join(".gitignore"),
        GitignoreTemplate
            .render()
            .context("Failed to render .es-fluent/.gitignore")?,
    )
    .context("Failed to write .es-fluent/.gitignore")?;

    let root_manifest = workspace.root_dir.join("Cargo.toml");
    let mut config =
        TempCrateConfig::from_manifest(&root_manifest, runner_target_dir(&workspace.root_dir))?;

    let crate_deps: Vec<MonolithicCrateDep> = workspace
        .crates
        .iter()
        .filter(|c| c.has_lib_rs)
        .map(|c| {
            Ok(MonolithicCrateDep {
                name: &c.name,
                path: super::utf8_path_string(
                    &c.manifest_dir,
                    &format!("workspace manifest directory for crate '{}'", c.name),
                )?,
                ident: library_target_ident(c)?,
                has_features: !c.fluent_features.is_empty(),
                features: &c.fluent_features,
            })
        })
        .collect::<Result<_>>()?;

    config.restore_member_profiles(
        crate_deps
            .iter()
            .map(|dep| dep.name.as_str())
            .chain(["es-fluent", "es-fluent-cli-helpers"]),
    );
    runner_crate.write_cargo_toml(&render_monolithic_cargo_toml(&crate_deps, &config)?)?;

    runner_crate.write_cargo_config(&render_cargo_config_toml(&config.target_dir)?)?;

    let main_rs = MonolithicMainRsTemplate { crates: crate_deps };
    super::write_if_changed(
        &src_dir.join("main.rs"),
        main_rs
            .render()
            .context("Failed to render .es-fluent/src/main.rs")?,
    )
    .context("Failed to write .es-fluent/src/main.rs")?;

    let workspace_lock = workspace.root_dir.join("Cargo.lock");
    let runner_lock = temp_store.base_dir().join("Cargo.lock");
    if workspace_lock.exists() {
        let lock_contents =
            fs::read(&workspace_lock).context("Failed to read workspace Cargo.lock")?;
        super::write_if_changed(&runner_lock, lock_contents)
            .context("Failed to copy Cargo.lock to .es-fluent/")?;
    }

    Ok(temp_store.base_dir().to_path_buf())
}

fn library_target_ident(krate: &crate::core::CrateInfo) -> Result<String> {
    let manifest_path = krate.manifest_dir.join("Cargo.toml");
    let manifest = Manifest::from_path(&manifest_path)
        .with_context(|| format!("Failed to read {}", manifest_path.display()))?;
    Ok(manifest
        .lib
        .and_then(|lib| lib.name)
        .unwrap_or_else(|| krate.name.rust_module_prefix().to_string())
        .replace('-', "_"))
}

/// Get the path to the monolithic binary if it exists.
pub fn get_monolithic_binary_path(workspace: &WorkspaceInfo) -> PathBuf {
    runner_target_dir(&workspace.root_dir)
        .join("debug")
        .join(format!("es-fluent-runner{}", std::env::consts::EXE_SUFFIX))
}

fn runner_target_dir(workspace_root: &Path) -> PathBuf {
    RunnerMetadataStore::temp_for_workspace(workspace_root)
        .base_dir()
        .join("target")
}

fn render_monolithic_cargo_toml(
    crate_deps: &[MonolithicCrateDep<'_>],
    config: &TempCrateConfig,
) -> Result<String> {
    let mut dependencies = cargo_manifest::DepsSet::new();
    for dep in crate_deps {
        dependencies.insert(dep.name.to_string(), monolithic_dep_value(dep));
    }
    dependencies.insert("es-fluent".to_string(), config.es_fluent_dep.clone());
    dependencies.insert(
        "es-fluent-cli-helpers".to_string(),
        config.es_fluent_cli_helpers_dep.clone(),
    );

    let mut package: Package = Package::new("es-fluent-temp".to_string(), "0.0.0".to_string());
    package.edition = Some(MaybeInherited::Local(Edition::E2024));
    package.publish = Some(MaybeInherited::Local(Publish::Flag(false)));

    let manifest = Manifest {
        package: Some(package),
        workspace: Some(Workspace::<toml::Value> {
            members: Vec::new(),
            default_members: None,
            exclude: None,
            resolver: None,
            dependencies: None,
            package: None,
            metadata: None,
            lints: None,
        }),
        dependencies: Some(dependencies),
        bin: vec![Product {
            name: Some("es-fluent-runner".to_string()),
            path: Some("src/main.rs".to_string()),
            edition: None,
            ..Default::default()
        }],
        ..Default::default()
    };

    let rendered = toml::to_string(&manifest).context("Failed to serialize runner Cargo.toml")?;
    let mut manifest = toml::from_str::<Value>(&rendered)
        .context("Failed to reparse generated runner Cargo.toml")?;
    let Value::Table(table) = &mut manifest else {
        bail!("Generated runner Cargo.toml did not serialize to a TOML table");
    };

    table.insert("workspace".to_string(), Value::Table(TomlMap::new()));
    for (key, value) in &config.manifest_overrides {
        table.insert(key.clone(), value.clone());
    }

    toml::to_string(&manifest).context("Failed to serialize runner Cargo.toml")
}

fn render_cargo_config_toml(target_dir: &Path) -> Result<String> {
    let mut build = TomlMap::new();
    build.insert(
        "target-dir".to_string(),
        Value::String(super::utf8_path_string(
            target_dir,
            "runner target directory",
        )?),
    );

    let mut config = TomlMap::new();
    config.insert("build".to_string(), Value::Table(build));

    toml::to_string(&Value::Table(config)).context("Failed to serialize runner config.toml")
}

fn monolithic_dep_value(dep: &MonolithicCrateDep<'_>) -> Dependency {
    Dependency::Detailed(DependencyDetail {
        path: Some(dep.path.clone()),
        features: if dep.has_features {
            Some(dep.features.to_vec())
        } else {
            None
        },
        ..Default::default()
    })
}

/// Run the monolithic binary directly (fast path) or build+run (slow path).
pub fn run_monolithic(
    workspace: &WorkspaceInfo,
    request: &RunnerRequest,
    force_run: bool,
) -> Result<String> {
    let runner = MonolithicRunner::new(workspace);
    validate_runner_temp_dir(runner.temp_store.base_dir())?;
    let encoded_request = request.encode()?;

    // Hash before building, so an input edited during the build makes the
    // cached runner stale instead of being recorded as built.
    let inputs = runner.current_inputs();
    if !force_run
        && runner.binary_path.exists()
        && inputs
            .as_ref()
            .is_some_and(|inputs| !runner.is_stale_for(inputs))
    {
        let mut cmd = Command::new(&runner.binary_path);
        cmd.arg(&encoded_request)
            .current_dir(runner.temp_store.base_dir());

        if env::var("NO_COLOR").is_err() {
            cmd.env("CLICOLOR_FORCE", "1");
        }

        let output = cmd.output().context("Failed to run monolithic binary")?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            bail!("Monolithic binary failed: {}", stderr);
        }

        return Ok(String::from_utf8_lossy_owned(output.stdout));
    }

    let args = vec![encoded_request];
    let build_started_at = std::time::SystemTime::now();
    let result = RunnerCrate::new(runner.temp_store.base_dir())
        .run_cargo(Some("es-fluent-runner"), &args)?;

    if let Some(inputs) = inputs {
        write_runner_cache(&runner, build_started_at, inputs);
    }

    Ok(result)
}

pub(super) fn write_runner_cache(
    runner: &MonolithicRunner<'_>,
    build_started_at: std::time::SystemTime,
    inputs: RunnerInputs,
) {
    use crate::generation::cache::RunnerCache;

    let Ok(runner_mtime) = fs::metadata(&runner.binary_path).and_then(|meta| meta.modified())
    else {
        return;
    };
    let cache = RunnerCache {
        crate_hashes: inputs.crate_hashes,
        runner_mtime: mtime_secs(runner_mtime),
        cli_version: CLI_VERSION.to_string(),
        runner_protocol_version: es_fluent_runner::RUNNER_PROTOCOL_VERSION,
        workspace_inputs_hash: inputs.workspace_inputs_hash,
        build_started_at: Some(build_started_at),
    };
    let _ = cache.save(runner.temp_store.base_dir());
}
