# Namespaces and file splitting

Namespaces route selected types into separate `.ftl` files instead of the
default `{crate}.ftl` resource. `EsFluent`, `EsFluentLabel`, and
`EsFluentVariants` support fixed namespace strings.

Use exactly one namespace source for each generated output. When multiple
derives are combined on one type, either inherit a shared namespace from
`#[fluent(namespace = ...)]` or set one on the specific
`#[fluent_label(...)]` / `#[fluent_variants(...)]` output, but do not combine
those namespace sources.

## Output layout

| Declaration    | File path                                     |
| -------------- | --------------------------------------------- |
| No namespace   | `assets_dir/{locale}/{domain}.ftl`             |
| With namespace | `assets_dir/{locale}/{domain}/{namespace}.ftl` |

When namespaces are enabled through the manager macros, the configured
namespace files are the canonical per-locale resources.
The package name is the default domain. `{domain}.ftl` remains an optional mixed-mode resource for non-namespaced
messages when it exists.

## Fixed names

`namespace = "name"` sets an explicit string namespace. Literal namespaces
must be safe locale-relative paths: no empty segments, `.`/`..`, backslashes,
absolute paths, surrounding whitespace, or `.ftl` suffix.

```rust
use es_fluent::EsFluent;

#[derive(EsFluent)]
#[fluent(namespace = "ui")]
pub struct Button<'a>(pub &'a str);
```

This writes the key to `assets_dir/{locale}/{domain}/ui.ftl`.

## Validation

Literal namespaces are validated as safe relative paths within the package's
domain. With `namespaces = [...]` in `i18n.toml`, the compiler and CLI also check
the literal against that allowlist.

## Replace a source-based namespace

To keep existing files, replace the source-based attribute with a literal
matching the namespace path under its domain. For example, a resource named
`assets_dir/en/my-package/ui/button.ftl` uses `namespace = "ui/button"`.

To merge a namespaced resource into the domain's base file, move its messages,
terms, attributes, and translator comments in every locale before removing the
attribute. Resolve duplicate IDs within the domain. Check the planned FTL
changes with `cargo es-fluent generate --dry-run` and
`cargo es-fluent clean --all-locales --dry-run` before committing the move.
