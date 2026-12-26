# es-fluent-manager-embedded

[![Codecov: es-fluent-manager-embedded][codecov-badge]][codecov]
[![crates.io: es-fluent-manager-embedded][crate-badge]][crate]

Embedded localization for general Rust applications, including CLIs, TUIs,
desktop apps, and services. Depend on this concrete manager alongside the
[`es-fluent`][facade] message facade. Keep an `EmbeddedI18n` in application
state for shared locale switching, or use `EmbeddedModules` to prepare
independent renderers for individual languages.

Requires Rust 1.101 or newer. The registration macro compiles the configured
locale files into the binary in every profile and target.

## Features

The default feature set enables `macros` and its implicit
`es-fluent-manager-macros` dependency feature.

| Feature | Default | Purpose |
| --- | --- | --- |
| `macros` | Yes | Re-exports the embedded `define_i18n_module!` registration macro. |
| `es-fluent-manager-macros` | Yes | Implicit feature enabling the optional registration-macro dependency. |

## Example

The example provides a [`WelcomeMessage` type][example-types], locale
configuration, fallback catalog, and [library module registration][example-assets].
For a shared locale, initialize the manager inside a function returning
`Result<(), es_fluent_manager_embedded::EmbeddedInitError>`.

~~~rust,ignore
use es_fluent_manager_embedded::EmbeddedI18n;
use unic_langid::langid;

let i18n = EmbeddedI18n::try_new_with_language(langid!("en"))?;
let welcome = WelcomeMessage {
    name: "John",
    count: 5,
};
println!("WelcomeMessage: {}", i18n.localize_message(&welcome));
~~~

It propagates initialization errors and renders
“WelcomeMessage: Welcome Message John 5” in English.

Clones share locale state. Use strict initialization or selection when every
linked application module must support the requested locale; failed selections
preserve the previous state. See the [public API][api] for selection semantics
and the [facade][facade] for package-local missing-message policy.

## Render in one language

The [complete executable][example-runtime] discovers modules once and prepares
a renderer for each language. A function that takes `&ReadyEmbeddedI18n`
can only be called after successful selection.

~~~rust,no_run
use es_fluent::FluentMessage;
use es_fluent_manager_embedded::{EmbeddedModules, ReadyEmbeddedI18n};
use unic_langid::langid;

fn render(i18n: &ReadyEmbeddedI18n, message: &dyn FluentMessage) -> String {
    i18n.localize_message(message)
}

fn example(message: &dyn FluentMessage) -> Result<(), Box<dyn std::error::Error>> {
    let modules = EmbeddedModules::try_discover()?;
    let english = modules.for_language(langid!("en"))?;
    println!("{}", render(&english, message));
    Ok(())
}
~~~

Each call to `for_language` builds independent localizers. Clones of a ready
handle keep the same language. Use `for_language_strict` to require support
from every runtime module. You can retry either method on the same modules.

[facade]: https://github.com/stayhydated/es-fluent/blob/master/crates/es-fluent/README.md
[api]: https://docs.rs/es-fluent-manager-embedded/latest/es_fluent_manager_embedded/struct.EmbeddedI18n.html
[example-types]: https://github.com/stayhydated/es-fluent/blob/master/examples/readme/src/lib.rs
[example-runtime]: https://github.com/stayhydated/es-fluent/blob/master/examples/readme/src/main.rs
[example-assets]: https://github.com/stayhydated/es-fluent/blob/master/examples/readme/src/i18n.rs
[codecov-badge]: https://codecov.io/gh/stayhydated/es-fluent/branch/master/graph/badge.svg?component=es-fluent-manager-embedded
[codecov]: https://codecov.io/gh/stayhydated/es-fluent
[crate-badge]: https://img.shields.io/crates/v/es-fluent-manager-embedded.svg?label=es-fluent-manager-embedded
[crate]: https://crates.io/crates/es-fluent-manager-embedded
