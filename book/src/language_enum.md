# Build a language picker

Use `iso-types`' `#[iso_locale]` to declare your application's supported
locales as an enum. The macro reads `i18n.toml` and the canonical locale
directories, includes the fallback locale, and supplies manager conversions.

## Configure the dependency

Choose an ISO Types release that uses your ES Fluent release line. The
embedded manager and the generated enum must share the same Fluent traits.
Use the following configuration with ISO Types 0.4 and ES Fluent 0.24.
If ISO Types 0.4 is unavailable in your registry, keep ISO Types 0.3 with
ES Fluent 0.23, including the embedded manager, build crate and CLI.

```toml
[dependencies]
es-fluent = "0.24.0"
es-fluent-manager-embedded = "0.24.0"
iso-types = { version = "0.4.0", features = ["locales", "fluent"] }

[build-dependencies]
es-fluent-build = "0.24.0"
```

When upgrading, check `cargo tree -d` for multiple versions of `es-fluent` or
`es-fluent-manager-core`. Upgrade the build crate and your chosen manager
together with the runtime. If your application uses Bevy or Dioxus, use its
manager on the same release line.

Configure `i18n.toml` and [track the assets in the build script](getting_started.md).
Register your embedded module and declare an empty enum in the package library.

```rust
use iso_types::iso_locale;

es_fluent_manager_embedded::define_i18n_module!();

#[iso_locale]
pub enum Languages {}
```

For directories `en`, `fr-FR`, and `zh-CN`, the generated variants are
`En`, `FrFr`, and `ZhCn`. The macro supplies `Clone`, `Copy`, `Debug`, `Eq`,
`Hash`, `PartialEq`, and Strum's `VariantArray`, `EnumIter`, `EnumCount`,
`FromRepr`, and `IntoStaticStr`. Import `iso_types::{VariantArray, IntoEnumIterator,
EnumCount}` for `Languages::VARIANTS`, `Languages::iter()`, and `Languages::COUNT`.
The slice and iterator follow canonical locale order. `code()` and `into_str()`
return the canonical tag in const contexts. `from_repr()` accepts a zero-based
ordinal in declaration order; use canonical tags for persistence.

`Default` selects the configured fallback. `FromStr` and `TryFrom` accept
supported Fluent or ICU language identifiers, preserving distinct errors
for malformed input, excluded data, and valid but unselected locales. Owned and
borrowed enum values convert into either identifier type. Parsing normalizes
current ISO representations with ICU4X; `eng-US` selects a configured `en-US`
locale. Deprecated aliases such as `iw-IL` return `LocaleConversionError::OutOfScope`.
Use ICU canonical tags for the fallback and locale directories.

The picker supports current living languages with CLDR modern locale coverage,
recommended modern scripts, and current regions. Locale variants and historical,
deprecated, or uncommon components are excluded. The macro checks this scope at
compile time, including for custom labels.

## Select and display a locale

Pass a variant directly to manager APIs that accept
`Into<LanguageIdentifier>`:

```rust,ignore
use iso_types::IntoEnumIterator as _;

let i18n = es_fluent_manager_embedded::EmbeddedI18n::try_new_with_language(Languages::En)?;
for language in Languages::iter() {
    println!("{}: {}", language.code(), i18n.localize_message(&language));
}
assert_eq!(i18n.localize_message(&Languages::FrFr), "French (France)");
i18n.select_language(Languages::FrFr)?;
assert_eq!(i18n.localize_message(&Languages::FrFr), "français (France)");
assert_eq!(Languages::FrFr.to_string(), "French (France)");
```

`Display` gives the English name. The embedded manager renders the built-in
picker labels in the selected interface language and falls back to English
when a translation is unavailable. In the example, `Languages::FrFr` displays
as `French (France)` in English and `français (France)` in French.

Store the locale code when saving a selection. Recompute the visible labels
after a language change. The application translation modules determine which
locales the manager supports.

## Own the language labels

Use custom mode to generate locale label keys in your package's FTL:

```rust
#[iso_types::iso_locale(custom)]
pub enum Languages {}
```

`cargo es-fluent generate` discovers this enum through inventory. The keys use
the exact locale tags, such as `en` and `fr-FR`, and belong to the declaring
package. Edit those messages to control the picker wording. `Display` continues
to render ICU4X's English label.
