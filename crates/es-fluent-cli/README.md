# es-fluent-cli

[![Codecov: es-fluent-cli][codecov-badge]][codecov]
[![crates.io: es-fluent-cli][crate-badge]][crate]

The Cargo subcommand for generating, validating, synchronizing, formatting,
inspecting, and cleaning `es-fluent` FTL resources for Rust application developers.

Requires Rust 1.101 or newer.

Run it as `cargo es-fluent <COMMAND>` or invoke the installed
`cargo-es-fluent` binary directly.

## Commands

From a configured crate or workspace root containing package-local `i18n.toml`,
locale assets, build-script tracking, and messages in library targets:

~~~sh
cargo es-fluent doctor
cargo es-fluent generate
cargo es-fluent status --all-locales
cargo es-fluent check --all-locales
~~~

`doctor` reports wiring issues, `generate` updates fallback FTL, and `status`
previews pending changes before `check` validates all locales.

| Command | Purpose |
| --- | --- |
| `generate` | Update fallback FTL from derives. |
| `watch` | Regenerate when Rust or configuration inputs change. |
| `check` | Validate locale setup and Rust/FTL alignment. |
| `status` | Preview pending localization work without editing files. |
| `doctor` | Diagnose configuration, build wiring, managers, and fallback catalog readiness. |
| `fmt` | Format selected FTL resources. |
| `sync` | Seed missing keys into existing locales. |
| `add-locale` | Create and seed locale directories. |
| `clean` | Remove stale generated entries or orphaned files. |
| `tree` | Inspect resource files, entries, and variables. |

Run `cargo es-fluent doctor` for a read-only setup report. Add `--output json`
for configuration, build-script, manager, policy, and catalog checks.
If `es-fluent-build` is optional, verify that your selected features enable
it before relying on the build script.

Inspect fallback resources or every locale:

~~~sh
cargo es-fluent tree
cargo es-fluent tree --all-locales
~~~

Commands that inspect derives collect inventory with `cargo check --lib`.
Keep localizable types in library modules and use matching versions of
`es-fluent`, its derive macros, and `es-fluent-build`.
Use package-owned domains and fixed namespace strings for resource routing.

The collector reuses the workspace's Cargo target and build directories.
`.es-fluent` stores the verified snapshot and small per-package metadata files,
which are reused on subsequent runs. Cargo's shared build cache can grow across
toolchains, profiles, targets, and dependency or feature changes.

Set `ES_FLUENT_DISPOSABLE_BUILD_CACHE=1` to use a temporary Cargo build directory
with incremental compilation disabled. Completed and failed collections clean
up that directory. An old `.es-fluent/target` from the linked runner is a separate
build cache that can be removed once the workspace uses the direct collector.

Use `--path` for a crate or workspace and `--package` for
one configured package. Preview destructive cleanup and aggressive generation
with `--dry-run`.

`generate`, `sync`, and `add-locale` check for duplicate IDs before writing or showing a
preview. Within one package, locale, and domain, a message `brand` conflicts
with a term `-brand` even when they live in different namespace files.
`clean` also checks for these conflicts among the files it merges. Resolve
duplicate IDs before retrying the preview.

Machine-readable output is available for `check`, `doctor`, `fmt`,
`sync`, `tree`, and `status`:

~~~sh
cargo es-fluent check --all-locales --output json
~~~

For a missing key, `check` names the expected file in `help`. Move an existing
translation there if it is in another namespace of the same domain. Paths
in the JSON `source` field stay plain even when terminal links are enabled.

## GitHub Actions

Run the repository-owned action from a workflow step:

~~~yaml
- uses: stayhydated/es-fluent/crates/es-fluent-cli@master
  with:
    path: .
    all_locales: true
    no_fallback_copy_check: false
~~~

Set `no_fallback_copy_check` to `true` only when all-locale validation should
allow translations that match the fallback text.

Set `force_run` to `true` to pass `--force-run` to the CLI. Older releases use
this flag to bypass the generated runner's staleness check. The direct collector
always runs `cargo check --lib` and can reuse Cargo artifacts with either setting.
For a temporary build directory, set `ES_FLUENT_DISPOSABLE_BUILD_CACHE: "1"`
in the action step's `env` with a CLI that uses the direct collector.

The action uses the latest stable Rust toolchain by default. Its `toolchain` input
selects another compatible toolchain when the checked workspace requires it.

The `version` input selects a published `es-fluent-cli` release or `latest`.
Without that input, an `es-fluent-cli-v*` action tag selects its matching release;
other action refs build the CLI from that ref.

[codecov-badge]: https://codecov.io/gh/stayhydated/es-fluent/branch/master/graph/badge.svg?component=es-fluent-cli
[codecov]: https://codecov.io/gh/stayhydated/es-fluent
[crate-badge]: https://img.shields.io/crates/v/es-fluent-cli.svg?label=es-fluent-cli
[crate]: https://crates.io/crates/es-fluent-cli
