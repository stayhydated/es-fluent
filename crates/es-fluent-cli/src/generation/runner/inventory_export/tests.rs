use super::*;
use crate::core::{CrateInfo, FluentParseMode, GenerationAction};
use crate::utils::{DiscoveryScope, discover_workspace_scoped};
use es_fluent_cli_helpers::{EsFluentGenerator, expected_inventory};
use es_fluent_runner::{FileTransaction, RunnerMetadataStore, RunnerRequest};
use es_fluent_shared::source::SourceLine;
use path_slash::PathExt as _;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

fn fixture() -> tempfile::TempDir {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("CLI crate is inside the workspace crates directory");
    let source = repo.join("tests/fixtures/multi-crate");
    let copy = tempfile::tempdir().expect("create fixture directory");
    for entry in walkdir::WalkDir::new(&source).min_depth(1) {
        let entry = entry.expect("read fixture");
        let path = copy
            .path()
            .join(entry.path().strip_prefix(&source).expect("fixture path"));
        if entry.file_type().is_dir() {
            fs::create_dir(path).expect("create fixture directory");
        } else {
            fs::copy(entry.path(), path).expect("copy fixture file");
        }
    }
    // Seed the same dependency versions as the checkout, including any yanked
    // version still present in its lockfile.
    fs::copy(repo.join("Cargo.lock"), copy.path().join("Cargo.lock"))
        .expect("seed fixture lockfile");
    let manifest = copy.path().join("Cargo.toml");
    let contents = fs::read_to_string(&manifest).expect("read fixture manifest");
    fs::write(
        &manifest,
        contents.replace(
            "../../../crates/",
            &format!("{}/crates/", repo.to_slash_lossy()),
        ),
    )
    .expect("use local es-fluent crates");
    copy
}

fn prepared_workspace(root: &Path) -> Result<(WorkspaceInfo, PathBuf)> {
    let workspace = discover_workspace_scoped(root, DiscoveryScope::All)?;
    let runner_dir = super::super::prepare_monolithic_runner_crate(&workspace)?;
    Ok((workspace, runner_dir))
}

fn resolve_fixture_lock(root: &Path) -> Result<()> {
    // The copied lockfile seeds versions. Resolve it for this fixture before collecting.
    let output = Command::new("cargo")
        .current_dir(root)
        .args(["metadata", "--format-version=1", "--quiet"])
        .output()?;
    ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

fn run_linked(runner_dir: &Path, build_dir: &Path, request: &RunnerRequest) -> Result<()> {
    let output = cargo_command(runner_dir, build_dir)
        .args(["run", "--quiet", "--bin", "es-fluent-runner", "--"])
        .arg(request.encode()?)
        .output()?;
    ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

fn generator(krate: &CrateInfo, mode: FluentParseMode) -> EsFluentGenerator {
    EsFluentGenerator::builder()
        .crate_name(krate.name.as_str())
        .manifest_dir(krate.manifest_dir.to_path_buf())
        .output_path(krate.ftl_output_dir.to_path_buf())
        .mode(mode)
        .build()
}

fn normalized(transaction: &FileTransaction) -> serde_json::Value {
    let mut value = serde_json::to_value(transaction).expect("serialize planned transaction");
    for entries in value
        .as_object_mut()
        .expect("transaction object")
        .values_mut()
    {
        let entries = entries.as_array_mut().expect("transaction entries");
        entries.sort_by_cached_key(|entry| {
            entry
                .get("path")
                .unwrap_or(entry)
                .as_str()
                .expect("transaction path")
                .to_owned()
        });
    }
    value
}

fn compare_plans(
    workspace: &WorkspaceInfo,
    runner: &Path,
    linked: &Path,
    snapshot: &Snapshot,
    macro_source_lines: Option<(SourceLine, SourceLine)>,
) -> Result<()> {
    let store = RunnerMetadataStore::new(runner);
    for krate in &workspace.crates {
        let items = &snapshot.packages[&krate.name];
        run_linked(runner, linked, &krate.check_request())?;
        let mut exported = expected_inventory(&krate.name, &krate.manifest_dir, items)?;
        let linked_inventory = store.read_inventory(&krate.name)?;
        if let Some((definition, invocation)) = macro_source_lines
            && krate.name == "owner-a"
        {
            let from_macro =
                |entry: &es_fluent_runner::ExpectedKey| entry.key.id().as_str() == "from_macro";
            let exported_entry = exported
                .expected_keys
                .iter_mut()
                .find(|entry| from_macro(entry))
                .context("missing exported macro key")?;
            let linked_entry = linked_inventory
                .expected_keys
                .iter()
                .find(|entry| from_macro(entry))
                .context("missing linked macro key")?;
            // Stable Span locations point at the definition. The linked
            // registry's line!() points at the outer macro invocation.
            assert_eq!(exported_entry.source_line, Some(definition));
            assert_eq!(linked_entry.source_line, Some(invocation));
            exported_entry.source_line = Some(invocation);
        }
        assert_eq!(
            exported, linked_inventory,
            "expected keys and source locations for {}",
            krate.name
        );

        for mode in [FluentParseMode::Conservative, FluentParseMode::Aggressive] {
            run_linked(
                runner,
                linked,
                &GenerationAction::Generate {
                    mode,
                    dry_run: false,
                }
                .to_runner_request(krate),
            )?;
            assert_eq!(
                normalized(&generator(krate, mode).plan_generate_from_inventory(items)?),
                normalized(&store.read_result(&krate.name)?.transaction),
                "generation for {} in {mode:?}",
                krate.name,
            );
        }

        let action = GenerationAction::Clean {
            all_locales: true,
            dry_run: false,
        };
        run_linked(runner, linked, &action.to_runner_request(krate))?;
        assert_eq!(
            normalized(
                &generator(krate, FluentParseMode::Conservative)
                    .plan_clean_from_inventory(true, items)?
            ),
            normalized(&store.read_result(&krate.name)?.transaction),
            "cleanup for {}",
            krate.name,
        );
    }
    Ok(())
}

#[test]
fn json_inventory_matches_linked_plans_and_publishes_only_complete_checks() -> Result<()> {
    let fixture = fixture();
    fs::OpenOptions::new()
        .append(true)
        .open(fixture.path().join("owner-a/i18n.toml"))?
        .write_all(b"fluent_feature = [\"embedded\"]\n")?;
    let owner_a = fixture.path().join("owner-a/src/lib.rs");
    let original = fs::read_to_string(&owner_a)?;
    fs::write(
        &owner_a,
        format!(
            r#"{original}

#[cfg(feature = "embedded")]
mod feature_types {{
    macro_rules! message {{
        () => {{
            #[derive(es_fluent::EsFluent)]
            #[fluent(namespace = file)]
            pub struct FromMacro;
        }};
    }}
    message!();
}}
"#
        ),
    )?;
    let (workspace, runner) = prepared_workspace(fixture.path())?;
    let _lock = super::super::acquire_monolithic_runner_lock(&workspace.root_dir)?;
    let linked = runner.join("test-linked");
    let check = runner.join("test-check");
    let snapshot_path = runner.join("inventory-snapshot.json");

    let first = collect(&workspace, &runner, &check, &snapshot_path)?;
    let owner = PackageName::try_new("owner-a")?;
    assert!(
        first.packages[&owner]
            .iter()
            .any(|item| item.name == "FromMacro")
    );
    let source = fs::read_to_string(&owner_a)?;
    let source_line = |line: &str| -> Result<SourceLine> {
        let position = source
            .lines()
            .position(|text| text.trim() == line)
            .context("macro fixture line")?;
        Ok(SourceLine::new(u32::try_from(position + 1)?))
    };
    compare_plans(
        &workspace,
        &runner,
        &linked,
        &first,
        Some((
            source_line("pub struct FromMacro;")?,
            source_line("message!();")?,
        )),
    )?;

    fs::write(&owner_a, &original)?;
    let second = collect(&workspace, &runner, &check, &snapshot_path)?;
    assert_ne!(first, second);
    assert!(
        second.packages[&owner]
            .iter()
            .all(|item| item.name != "FromMacro")
    );

    fs::write(&owner_a, "")?;
    let empty = collect(&workspace, &runner, &check, &snapshot_path)?;
    assert!(empty.packages[&owner].is_empty());
    compare_plans(&workspace, &runner, &linked, &empty, None)?;

    let owner_a_info = workspace
        .crates
        .iter()
        .find(|krate| krate.name == "owner-a")
        .context("owner-a fixture package")?;
    fs::write(
        &owner_a,
        r#"
use es_fluent::registry::{__macro, FtlTypeInfo, FtlVariant, RegisteredFtlType};
use es_fluent::meta::TypeKind;

static VARIANTS: &[FtlVariant] = &[__macro::ftl_variant(
    "Manual", __macro::static_entry_id("manual"), &[], module_path!(), line!(),
)];
static INFO: FtlTypeInfo = __macro::ftl_type_info(
    TypeKind::Struct, "Manual", VARIANTS, __macro::ftl_scope("owner-a", None),
    "src/lib.rs", module_path!(), None,
);
es_fluent::__inventory::submit!(RegisteredFtlType(&INFO));
"#,
    )?;
    let empty_snapshot = fs::read(&snapshot_path)?;
    assert!(collect(&workspace, &runner, &check, &snapshot_path).is_err());
    assert_eq!(fs::read(&snapshot_path)?, empty_snapshot);

    let before_failure = fs::read(&snapshot_path)?;
    let resource_path = fixture.path().join("owner-a/i18n/en/owner-a.ftl");
    let resource = fs::read(&resource_path)?;

    fs::write(&owner_a, "compile_error!(\"failed inventory check\");")?;
    assert!(collect(&workspace, &runner, &check, &snapshot_path).is_err());
    assert_eq!(fs::read(&snapshot_path)?, before_failure);
    assert_eq!(fs::read(&resource_path)?, resource);

    fs::write(&owner_a, "")?;
    let build_script = fixture.path().join("owner-a/build.rs");
    let original_script = fs::read(&build_script)?;
    fs::write(&build_script, "fn main() {}")?;
    let error = collect(&workspace, &runner, &check, &snapshot_path).expect_err("missing export");
    assert!(format!("{error:#}").contains("read inventory for owner-a"));
    assert_eq!(fs::read(&snapshot_path)?, before_failure);

    fs::remove_dir_all(&check)?;
    let saved = read_snapshot(&snapshot_path, &workspace)?;
    assert_eq!(saved, empty);
    let plan = generator(owner_a_info, FluentParseMode::Conservative)
        .plan_clean_from_inventory(true, &saved.packages[&owner])?;
    assert!(plan.mutations().iter().any(
        |mutation| mutation.path().ends_with("owner-a.ftl") && mutation.replacement().is_none()
    ));
    assert_eq!(fs::read(&resource_path)?, resource);

    fs::write(build_script, original_script)?;
    fs::write(&owner_a, original)?;
    fs::write(
        fixture.path().join("owner-b/src/api.rs"),
        "compile_error!(\"unselected library\");",
    )?;
    let mut selected = workspace;
    selected.crates.retain(|krate| krate.name == "owner-a");
    super::super::prepare_monolithic_runner_crate(&selected)?;
    let scoped = collect(&selected, &runner, &check, &snapshot_path)?;
    assert_eq!(scoped.packages.len(), 1);
    assert!(!scoped.packages[&owner].is_empty());
    Ok(())
}

#[test]
fn direct_workspace_inventory_matches_linked_feature_and_profile_selection() -> Result<()> {
    let fixture = fixture();
    let root = fixture.path();
    fs::OpenOptions::new()
        .append(true)
        .open(root.join("Cargo.toml"))?
        .write_all(b"\n[profile.dev.package.owner-b]\ndebug-assertions = false\n")?;
    fs::OpenOptions::new()
        .append(true)
        .open(root.join("owner-a/i18n.toml"))?
        .write_all(b"fluent_feature = [\"embedded\"]\n")?;
    let manifest = root.join("owner-a/Cargo.toml");
    let text = fs::read_to_string(&manifest)?;
    fs::write(
        manifest,
        text.replace(
            "[dependencies]",
            "[dependencies]\nother = { package = \"owner-b\", path = \"../owner-b\", features = [\"unified\"] }",
        ),
    )?;
    let manifest = root.join("owner-b/Cargo.toml");
    let text = fs::read_to_string(&manifest)?;
    fs::write(
        manifest,
        text.replace("[features]", "[features]\nunified = []"),
    )?;
    fs::OpenOptions::new()
        .append(true)
        .open(root.join("owner-a/src/lib.rs"))?
        .write_all(
            br#"
#[cfg(feature = "embedded")]
#[derive(EsFluent)]
pub struct ConfiguredFeature;
"#,
        )?;
    fs::OpenOptions::new()
        .append(true)
        .open(root.join("owner-b/src/api.rs"))?
        .write_all(
            br#"
#[cfg(feature = "unified")]
#[derive(EsFluent)]
pub struct UnifiedFeature;

#[cfg(not(debug_assertions))]
#[derive(EsFluent)]
pub struct ProfileOverride;

#[cfg(target_arch = "wasm32")]
#[derive(EsFluent)]
pub struct WasmTarget;
"#,
        )?;

    resolve_fixture_lock(root)?;
    let lockfile = fs::read(root.join("Cargo.lock"))?;
    let workspace = discover_workspace_scoped(root, DiscoveryScope::All)?;
    let snapshot_path = root.join("inventory.json");
    let snapshot = collect_workspace(
        &workspace,
        &snapshot_path,
        None,
        CargoBuildCache::Disposable,
    )?;
    assert_eq!(fs::read(root.join("Cargo.lock"))?, lockfile);
    assert!(!root.join(".es-fluent/Cargo.toml").exists());

    let package_a = PackageName::try_new("owner-a")?;
    let package_b = PackageName::try_new("owner-b")?;
    assert!(
        snapshot.packages[&package_a]
            .iter()
            .any(|item| item.name == "ConfiguredFeature")
    );
    let b_names = snapshot.packages[&package_b]
        .iter()
        .map(|item| item.name.as_str())
        .collect::<Vec<_>>();
    assert!(b_names.contains(&"UnifiedFeature"));
    assert!(b_names.contains(&"ProfileOverride"));
    assert!(!b_names.contains(&"WasmTarget"));

    let _lock = super::super::acquire_monolithic_runner_lock(&workspace.root_dir)?;
    let runner = super::super::prepare_monolithic_runner_crate(&workspace)?;
    compare_plans(
        &workspace,
        &runner,
        &runner.join("test-linked"),
        &snapshot,
        None,
    )?;

    // Cross-target collection is opt-in for this test because it needs the Wasm standard library.
    if std::env::var_os("ES_FLUENT_TEST_WASM_INVENTORY").is_some() {
        let wasm = collect_workspace(
            &workspace,
            &snapshot_path,
            Some("wasm32-unknown-unknown"),
            CargoBuildCache::Disposable,
        )?;
        assert!(
            wasm.packages[&package_b]
                .iter()
                .any(|item| item.name == "WasmTarget")
        );
        assert_eq!(
            snapshot.packages[&package_b].len() + 1,
            wasm.packages[&package_b].len()
        );
    }
    Ok(())
}

#[test]
fn direct_inventory_reuses_the_workspace_cache_or_disposes_it() -> Result<()> {
    let fixture = fixture();
    let root = fixture.path().canonicalize()?;
    let config = root.join(".cargo");
    fs::create_dir_all(&config)?;
    fs::write(
        config.join("config.toml"),
        r#"[build]
target-dir = "app-target"
build-dir = "app-build"
"#,
    )?;
    let owner = root.join("owner-a");
    fs::write(
        owner.join("build.rs"),
        r#"
fn main() {
    es_fluent_build::track_i18n_assets();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("observed-out-dir");
    std::fs::write(path, std::env::var("OUT_DIR").unwrap()).unwrap();
}
"#,
    )?;
    resolve_fixture_lock(&root)?;
    let mut workspace = discover_workspace_scoped(&root, DiscoveryScope::All)?;
    workspace.crates.retain(|krate| krate.name == "owner-a");
    let snapshot_path = root.join("inventory.json");
    let observed = owner.join("observed-out-dir");

    let mut shared = workspace_check_command(&workspace, None)?;
    // Exercise the fixture's Cargo configuration independently of the test host's cache settings.
    shared
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("CARGO_BUILD_TARGET_DIR")
        .env_remove("CARGO_BUILD_BUILD_DIR");
    let expected = collect_checked(
        &workspace,
        &mut shared,
        &snapshot_path,
        CheckKind::Workspace,
        CargoBuildCache::default(),
    )?;
    let shared_out = PathBuf::from(fs::read_to_string(&observed)?);
    assert!(
        shared_out
            .canonicalize()?
            .starts_with(root.join("app-build"))
    );
    assert!(shared_out.is_dir());
    assert!(!shared_out.join(inventory::EXPORT_FILE).exists());
    assert_eq!(
        collect_checked(
            &workspace,
            &mut shared,
            &snapshot_path,
            CheckKind::Workspace,
            CargoBuildCache::default(),
        )?,
        expected
    );
    assert_eq!(PathBuf::from(fs::read_to_string(&observed)?), shared_out);

    let regular = shared
        .env_remove(INVENTORY_RUNNER_ENV)
        .env_remove(inventory::COLLECTION_ENV)
        .env_remove(inventory::EXPORT_DIR_ENV)
        .output()?;
    ensure!(
        regular.status.success(),
        "regular Cargo check after collection failed: {}",
        String::from_utf8_lossy(&regular.stderr)
    );

    let disposable = collect_workspace(
        &workspace,
        &snapshot_path,
        None,
        CargoBuildCache::Disposable,
    )?;
    assert_eq!(disposable, expected);
    let disposable_out = PathBuf::from(fs::read_to_string(&observed)?);
    assert_ne!(disposable_out, shared_out);
    assert!(!disposable_out.exists());
    assert!(shared_out.is_dir());
    let saved = read_snapshot(&snapshot_path, &workspace)?;
    assert_eq!(saved, expected);
    let krate = &workspace.crates[0];
    generator(krate, FluentParseMode::Conservative)
        .plan_generate_from_inventory(&saved.packages[&krate.name])?;

    let original = fs::read(&snapshot_path)?;
    fs::write(
        owner.join("src/lib.rs"),
        "compile_error!(\"inventory fixture failure\");",
    )?;
    assert!(
        collect_workspace(
            &workspace,
            &snapshot_path,
            None,
            CargoBuildCache::Disposable,
        )
        .is_err()
    );
    let failed_out = PathBuf::from(fs::read_to_string(&observed)?);
    assert_ne!(failed_out, disposable_out);
    assert!(!failed_out.exists());
    assert_eq!(fs::read(&snapshot_path)?, original);
    Ok(())
}

#[test]
fn direct_inventory_rejects_ambiguous_build_dependency_units() -> Result<()> {
    let fixture = fixture();
    let root = fixture.path();
    fs::OpenOptions::new()
        .append(true)
        .open(root.join("owner-a/Cargo.toml"))?
        .write_all(b"schema = { package = \"owner-b\", path = \"../owner-b\", features = [\"embedded\"] }\n")?;
    resolve_fixture_lock(root)?;
    let workspace = discover_workspace_scoped(root, DiscoveryScope::All)?;
    let snapshot_path = root.join("inventory.json");
    let mut selected = workspace.clone();
    selected.crates.retain(|krate| krate.name == "owner-a");
    collect_workspace(&selected, &snapshot_path, None, CargoBuildCache::Disposable)?;
    let before = fs::read(&snapshot_path)?;
    let error = collect_workspace(
        &workspace,
        &snapshot_path,
        None,
        CargoBuildCache::Disposable,
    )
    .expect_err("target and build dependencies should not share a snapshot entry");
    assert!(
        error
            .to_string()
            .contains("ambiguous checked library for owner-b"),
        "{error:#}"
    );
    assert_eq!(fs::read(&snapshot_path)?, before);
    Ok(())
}

#[test]
fn json_inventory_reports_duplicate_keys() -> Result<()> {
    let fixture = fixture();
    let source = fixture.path().join("owner-a/src/lib.rs");
    fs::OpenOptions::new()
        .append(true)
        .open(source)?
        .write_all(
            br#"
mod duplicate {
    #[derive(es_fluent::EsFluent)]
    pub struct OwnerAGreeting<'a> { pub name: &'a str }
}
"#,
        )?;
    let (workspace, runner) = prepared_workspace(fixture.path())?;
    let _lock = super::super::acquire_monolithic_runner_lock(&workspace.root_dir)?;
    let linked = runner.join("test-linked");
    let check = runner.join("test-check");
    let snapshot = collect(
        &workspace,
        &runner,
        &check,
        &runner.join("inventory-snapshot.json"),
    )?;
    let krate = &workspace.crates[0];
    let linked_error = run_linked(&runner, &linked, &krate.check_request()).expect_err("duplicate");
    let json_error = expected_inventory(
        &krate.name,
        &krate.manifest_dir,
        &snapshot.packages[&krate.name],
    )
    .expect_err("duplicate");
    for error in [linked_error.to_string(), json_error.to_string()] {
        assert!(
            error.contains("duplicate generated FTL key 'owner_a_greeting'"),
            "{error}"
        );
        assert_eq!(error.matches("src/lib.rs:").count(), 2, "{error}");
    }
    Ok(())
}

#[test]
fn rejects_corrupt_or_mismatched_receipts() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join(inventory::EXPORT_FILE);
    let mut receipt = ExportReceipt {
        format: inventory::FORMAT,
        collection: String::from("old"),
        package: String::from("owner-a"),
        manifest_dir: temp.path().to_path_buf(),
    };
    fs::write(&path, serde_json::to_vec(&receipt)?)?;
    receipt.collection = String::from("current");
    assert!(read_export(&path, &receipt).is_err());

    let mut bytes = serde_json::to_vec(&receipt)?;
    bytes.extend_from_slice(b"\n{invalid");
    fs::write(&path, bytes)?;
    assert!(read_export(&path, &receipt).is_err());
    Ok(())
}

#[test]
#[ignore = "requires a disposable large workspace with the local es-fluent crates"]
fn compare_inventory_collectors_on_large_workspace() -> Result<()> {
    let root = std::env::var_os("ES_FLUENT_INVENTORY_BENCH_WORKSPACE")
        .context("set ES_FLUENT_INVENTORY_BENCH_WORKSPACE to a disposable workspace copy")?;
    let (mut workspace, runner) = prepared_workspace(Path::new(&root))?;
    if let Ok(packages) = std::env::var("ES_FLUENT_INVENTORY_BENCH_PACKAGES") {
        workspace
            .crates
            .retain(|krate| packages.split(',').any(|name| krate.name == name));
        super::super::prepare_monolithic_runner_crate(&workspace)?;
    }
    let _lock = super::super::acquire_monolithic_runner_lock(&workspace.root_dir)?;
    let linked = runner.join("bench-linked");
    let check = runner.join("bench-check");
    let snapshot_path = runner.join("inventory-snapshot.json");
    ensure!(
        !linked.exists() && !check.exists(),
        "benchmark needs empty Cargo directories"
    );
    let krate = workspace
        .crates
        .first()
        .context("select at least one package")?;
    for phase in ["cold", "after edit"] {
        measure_build(&format!("{phase} linked"), &linked, || {
            run_linked(&runner, &linked, &krate.check_request())
        })?;
        let snapshot = measure_build(&format!("{phase} JSON"), &check, || {
            collect(&workspace, &runner, &check, &snapshot_path)
        })?;
        compare_plans(&workspace, &runner, &linked, &snapshot, None)?;
        if phase == "cold" {
            let source = krate
                .library_target_path
                .as_ref()
                .context("no benchmark library")?;
            fs::OpenOptions::new()
                .append(true)
                .open(source)?
                .write_all(b"\n// Inventory benchmark source edit.\n")?;
        }
    }
    fs::remove_dir_all(&check)?;
    let start = Instant::now();
    let snapshot = read_snapshot(&snapshot_path, &workspace)?;
    for krate in &workspace.crates {
        let items = &snapshot.packages[&krate.name];
        expected_inventory(&krate.name, &krate.manifest_dir, items)?;
        generator(krate, FluentParseMode::Conservative).plan_generate_from_inventory(items)?;
    }
    eprintln!(
        "JSON planning after Cargo cleanup: {:?}, {} snapshot bytes",
        start.elapsed(),
        fs::metadata(snapshot_path)?.len()
    );
    Ok(())
}

#[test]
#[ignore = "requires a disposable workspace and builds its linked runner"]
fn compare_direct_inventory_with_linked_workspace() -> Result<()> {
    let root = std::env::var_os("ES_FLUENT_INVENTORY_BENCH_WORKSPACE")
        .context("set ES_FLUENT_INVENTORY_BENCH_WORKSPACE to a disposable workspace copy")?;
    let root = Path::new(&root);
    let mut workspace = discover_workspace_scoped(root, DiscoveryScope::All)?;
    if let Ok(packages) = std::env::var("ES_FLUENT_INVENTORY_BENCH_PACKAGES") {
        workspace
            .crates
            .retain(|krate| packages.split(',').any(|name| krate.name == name));
    }
    let _lock = super::super::acquire_monolithic_runner_lock(&workspace.root_dir)?;
    let runner = super::super::prepare_monolithic_runner_crate(&workspace)?;
    let snapshot_path = runner.join("direct-inventory.json");
    let cache = if std::env::var_os("ES_FLUENT_INVENTORY_BENCH_DISPOSABLE").is_some() {
        CargoBuildCache::Disposable
    } else {
        CargoBuildCache::default()
    };
    let snapshot = if let Some(binary) = std::env::var_os("ES_FLUENT_INVENTORY_BENCH_CLI") {
        collect_with_wrapper(&workspace, &snapshot_path, Path::new(&binary), cache)?
    } else {
        collect_workspace(&workspace, &snapshot_path, None, cache)?
    };
    for (package, items) in &snapshot.packages {
        eprintln!(
            "{package}: {} types, {} keys",
            items.len(),
            items.iter().map(|item| item.variants.len()).sum::<usize>()
        );
    }
    compare_plans(
        &workspace,
        &runner,
        &runner.join("direct-linked"),
        &snapshot,
        None,
    )?;
    Ok(())
}

fn measure_build<T>(label: &str, path: &Path, build: impl FnOnce() -> Result<T>) -> Result<T> {
    use std::sync::mpsc;
    use std::time::Duration;

    std::thread::scope(|scope| {
        let (stop, sampler) = mpsc::channel::<()>();
        let samples = scope.spawn(move || {
            let mut peak = 0;
            while sampler.recv_timeout(Duration::from_secs(1))
                == Err(mpsc::RecvTimeoutError::Timeout)
            {
                // Files can disappear during linking. The next sample retries.
                if let Ok(sample) = disk_bytes(path) {
                    peak = peak.max(sample);
                }
            }
            peak
        });
        let start = Instant::now();
        let result = build();
        let elapsed = start.elapsed();
        drop(stop);
        let peak = samples.join().expect("disk sampler");
        let result = result?;
        let retained = disk_bytes(path)?;
        eprintln!(
            "{label}: {elapsed:?}, peak sampled {} bytes, retained {retained} bytes",
            peak.max(retained)
        );
        Ok(result)
    })
}

fn disk_bytes(path: &Path) -> Result<u64> {
    let output = Command::new("du").args(["-s", "-B1"]).arg(path).output()?;
    ensure!(output.status.success(), "du failed for {}", path.display());
    let stdout = std::str::from_utf8(&output.stdout)?;
    Ok(stdout
        .split_whitespace()
        .next()
        .context("missing du output")?
        .parse()?)
}
