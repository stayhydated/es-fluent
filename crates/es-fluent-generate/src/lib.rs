#![doc = include_str!("../README.md")]

pub use es_fluent_runner::FileTransaction;
use es_fluent_shared::EsFluentResult;
pub use es_fluent_shared::FluentParseMode;
use es_fluent_shared::inventory::InventoryType;
use es_fluent_shared::registry::FtlTypeInfo;
use std::path::Path;

mod ast_build;
pub mod ftl;
mod io;
mod merge;
mod model;
mod pipeline;

pub mod clean;
pub mod error;
pub mod formatting;
pub mod value;

use pipeline::OutputOperation;

#[cfg(test)]
pub(crate) use ast_build::{create_group_comment_entry, create_message_entry};
#[cfg(test)]
pub(crate) use io::{print_diff, write_or_preview};
#[cfg(test)]
pub(crate) use io::{read_existing_resource, write_updated_resource};
#[cfg(test)]
pub(crate) use merge::{
    MergeBehavior, collect_existing_keys, group_comment_name, insert_late_relocated,
    remove_empty_group_comments, smart_merge,
};
#[cfg(test)]
pub(crate) use model::{OwnedTypeInfo, OwnedVariant};

/// Generates a Fluent translation file from a list of `FtlTypeInfo` objects.
pub fn generate<P: AsRef<Path>, M: AsRef<Path>, I: AsRef<FtlTypeInfo>>(
    crate_name: &str,
    i18n_path: P,
    manifest_dir: M,
    items: &[I],
    mode: FluentParseMode,
    dry_run: bool,
) -> EsFluentResult<bool> {
    let transaction = plan_generate(crate_name, i18n_path, manifest_dir, items, mode)?;
    io::apply_transaction(&transaction, dry_run)
}

/// Plans all fallback FTL mutations without writing them.
pub fn plan_generate<P: AsRef<Path>, M: AsRef<Path>, I: AsRef<FtlTypeInfo>>(
    crate_name: &str,
    i18n_path: P,
    manifest_dir: M,
    items: &[I],
    mode: FluentParseMode,
) -> EsFluentResult<FileTransaction> {
    let inventory = items
        .iter()
        .map(|item| InventoryType::from(item.as_ref()))
        .collect::<Vec<_>>();
    plan_generate_inventory(
        crate_name,
        i18n_path.as_ref(),
        manifest_dir.as_ref(),
        &inventory,
        mode,
    )
}

/// Plans generation from owned inventory records.
#[doc(hidden)]
pub fn plan_generate_inventory(
    crate_name: &str,
    i18n_path: &Path,
    manifest_dir: &Path,
    items: &[InventoryType],
    mode: FluentParseMode,
) -> EsFluentResult<FileTransaction> {
    let mut transaction = FileTransaction::default();

    let outputs = pipeline::plan_outputs(crate_name, i18n_path, manifest_dir, items)?;
    let mut operation = OutputOperation::generate(mode, i18n_path, &outputs)?;
    for output in outputs {
        pipeline::plan_output_operation(output, &mut operation, &mut transaction)?;
    }

    Ok(transaction)
}

#[cfg(test)]
mod tests;

/// Applies or previews a previously planned FTL transaction.
pub fn apply_transaction(transaction: &FileTransaction, dry_run: bool) -> EsFluentResult<bool> {
    io::apply_transaction(transaction, dry_run)
}

/// Renders a planned FTL transaction for a dry-run report.
#[doc(hidden)]
pub fn render_transaction_preview(transaction: &FileTransaction) -> String {
    io::render_transaction_preview(transaction)
}
