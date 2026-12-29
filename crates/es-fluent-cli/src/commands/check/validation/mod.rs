mod context;
mod loaded;

#[cfg(test)]
mod tests;

use self::context::ValidationContext;
use super::inventory::ExpectedKeys;
use crate::core::{CrateInfo, ValidationIssue};
use crate::ftl::LocaleContext;
use anyhow::Result;
use std::path::Path;

#[derive(Clone, Copy, Default)]
pub(super) struct ValidationOptions {
    pub(super) all_locales: bool,
    pub(super) check_fallback_copies: bool,
    pub(super) terminal_links: bool,
}

pub(super) fn validate_crate(
    krate: &CrateInfo,
    workspace_root: &Path,
    temp_dir: &Path,
    options: ValidationOptions,
) -> Result<Vec<ValidationIssue>> {
    let expected_keys = super::inventory::read_inventory_file(temp_dir, &krate.name)?;
    validate_ftl_files(krate, workspace_root, &expected_keys, options)
}

fn validate_ftl_files(
    krate: &CrateInfo,
    workspace_root: &Path,
    expected_keys: &ExpectedKeys,
    options: ValidationOptions,
) -> Result<Vec<ValidationIssue>> {
    let locale_ctx = LocaleContext::from_crate(krate, options.all_locales)?;
    let ctx = ValidationContext {
        expected_keys,
        owner: krate.name.as_str(),
        workspace_root,
        manifest_dir: &krate.manifest_dir,
        assets_dir: &locale_ctx.assets_dir,
        terminal_links: options.terminal_links,
    };
    let check_fallback_copies =
        options.all_locales && options.check_fallback_copies && locale_ctx.check_fallback_copies;
    // Loaded once, then used for the fallback-copy comparison and as the
    // fallback locale's own files in the loop below.
    let mut fallback_files =
        check_fallback_copies.then(|| locale_ctx.discover_and_load_files(&locale_ctx.fallback));
    let fallback_keys = fallback_files
        .as_ref()
        .and_then(|files| files.as_ref().ok())
        .map(|files| loaded::collect_fallback_keys(&ctx, files));

    let mut issues = Vec::new();

    for locale in &locale_ctx.locales {
        let loaded_files = fallback_files
            .take_if(|_| locale == &locale_ctx.fallback)
            .unwrap_or_else(|| locale_ctx.discover_and_load_files(locale));
        match loaded_files {
            Ok(loaded_files) => {
                issues.extend(loaded::validate_loaded_ftl_files(
                    &ctx,
                    loaded_files,
                    locale,
                    &locale_ctx.fallback,
                    fallback_keys.as_ref(),
                ));
            },
            Err(error) => {
                let issue = match error.downcast_ref::<crate::ftl::FtlLoadError>() {
                    Some(load) => ctx.syntax_error_issue(locale, &load.path, load.to_string()),
                    None => ctx.syntax_error_issue(
                        locale,
                        &crate::ftl::main_ftl_path(
                            &locale_ctx.assets_dir,
                            locale,
                            &locale_ctx.crate_name,
                        ),
                        format!("Failed to discover FTL files: {error}"),
                    ),
                };
                issues.push(issue);
            },
        }
    }

    Ok(issues)
}
