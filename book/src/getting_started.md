# Getting started

This tutorial creates a Rust binary that generates a fallback Fluent resource
and prints a typed localized message. Run the commands from a Cargo package
with both `src/lib.rs` and `src/main.rs`. The CLI discovers localizable types
through library targets.

## Install dependencies

Use the CLI and crates from the same release line, or build all of them from
one source checkout.

### Published crates

ES Fluent 0.24 requires Rust 1.101 or newer. If your messages use Jiff 0.2,
[move their temporal fields to Jiff 1](deriving_messages.md#migrate-chrono-arguments-to-jiff)
when you upgrade. Replace `Zoned` with `ZonedDateTime` and
`Timestamp::to_zoned` with `Timestamp::to_zoned_datetime`.

Add these dependencies to `Cargo.toml`.

~~~toml
[dependencies]
es-fluent = "0.24"
es-fluent-manager-embedded = "0.24"
unic-langid = "0.9"

[build-dependencies]
es-fluent-build = "0.24"
~~~

Install the matching CLI from crates.io.

~~~sh
cargo install es-fluent-cli --version 0.24.0 --locked
~~~

Alternatively, install a prebuilt binary with
[cargo-binstall](https://github.com/cargo-bins/cargo-binstall).

~~~sh
cargo binstall es-fluent-cli --version '=0.24.0'
~~~

The 0.24 CLI requires inventory format 2 from `es-fluent`, `es-fluent-derive`
and `es-fluent-build`. The `0.21.2` and `0.22.0` crates predate that format.
If you see `unsupported inventory producer`, use the same release line for
the CLI and all three crates. Your FTL files can stay as they are.

### Working from source

If the checkout is next to your application at `../es-fluent`, use these
dependencies in place of the registry example.

~~~toml
[dependencies]
es-fluent = { path = "../es-fluent/crates/es-fluent" }
es-fluent-manager-embedded = { path = "../es-fluent/crates/es-fluent-manager-embedded" }
unic-langid = "0.9"

[build-dependencies]
es-fluent-build = { path = "../es-fluent/crates/es-fluent-build" }
~~~

Run the CLI from the same checkout without replacing your installed command.
In the application directory, define this shell function and use
`es_fluent_local` wherever the rest of the tutorial uses `cargo es-fluent`.

~~~sh
es_fluent_local() {
    cargo run --locked --manifest-path ../es-fluent/crates/es-fluent-cli/Cargo.toml \
        -- es-fluent "$@"
}
es_fluent_local --version
~~~

## Configure locale assets

Create `i18n.toml` next to `Cargo.toml`:

~~~toml
fallback_language = "en"
assets_dir = "assets/locales"
~~~

Create the fallback locale directory:

~~~sh
mkdir -p assets/locales/en
~~~

Create Cargo's default custom-build target to track locale changes and write the
build manifest, including the strict fallback-message catalog:

~~~rust,no_run
// build.rs
fn main() {
    es_fluent_build::track_i18n_assets();
}
~~~

See [Configure a project](configuration.md) for the package-local
missing-message policy, feature-gated derives, namespace allowlists, additional
domains, and validation settings.

## Define the runtime module

Create a library-reachable manager module:

~~~rust
// src/i18n.rs
pub use es_fluent_manager_embedded::{
    EmbeddedI18n as I18n, EmbeddedInitError, LocalizationError,
};

es_fluent_manager_embedded::define_i18n_module!();
~~~

Define a typed message in the library target:

~~~rust
// src/lib.rs
pub mod i18n;

use es_fluent::EsFluent;

#[derive(EsFluent)]
pub struct Greeting<'a> {
    pub name: &'a str,
}
~~~

## Generate fallback FTL

Verify the setup, then generate:

~~~sh
cargo es-fluent doctor
cargo es-fluent generate
~~~

For a package named `my-crate`, generation creates
`assets/locales/en/my-crate.ftl` with an entry like:

~~~ftl
## Greeting

greeting = Greeting { $name }
~~~

Replace the generated value with fallback-language copy:

~~~ftl
## Greeting

greeting = Hello, { $name }!
~~~

Conservative generation preserves edited values on later runs.

## Localize the message

A package named `my-crate` is imported as `my_crate` from
its binary target:

~~~rust
// src/main.rs
use my_crate::{Greeting, i18n::I18n};
use unic_langid::langid;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let i18n = I18n::try_new_with_language(langid!("en"))?;
    println!("{}", i18n.localize_message(&Greeting { name: "Ada" }));
    Ok(())
}
~~~

Run the program:

~~~sh
cargo run
~~~

It prints:

~~~text
Hello, Ada!
~~~

## Continue the workflow

After adding or changing localizable types, use:

~~~sh
cargo es-fluent generate
cargo es-fluent status --all-locales
~~~

Add a translated locale with:

~~~sh
cargo es-fluent add-locale fr-FR
~~~

Then edit the seeded FTL and run
`cargo es-fluent check --all-locales`. See
[CLI reference](cli.md) for command behavior and
[Runtime managers](managers.md) for Dioxus and Bevy setup.
