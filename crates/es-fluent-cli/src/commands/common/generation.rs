use crate::{
    core::{CrateInfo, GenerateResult, GenerationAction, WorkspaceInfo},
    generation::InventoryExecutor,
    utils::ui,
};

/// Collect inventory for the selected crates and commit their plans together.
///
/// The direct collector always checks through Cargo. Only the legacy runner
/// used by tests consults `force_run` to skip its staleness check.
pub fn run_generation_for_crates(
    workspace: &WorkspaceInfo,
    crates: &[CrateInfo],
    action: &GenerationAction,
    force_run: bool,
    show_progress: bool,
) -> Vec<GenerateResult> {
    run_generation_for_crates_with_transaction(
        workspace,
        crates,
        action,
        force_run,
        show_progress,
        es_fluent_runner::FileTransaction::default(),
    )
}

pub(crate) fn run_generation_for_crates_with_transaction(
    workspace: &WorkspaceInfo,
    crates: &[CrateInfo],
    action: &GenerationAction,
    force_run: bool,
    show_progress: bool,
    additional_transaction: es_fluent_runner::FileTransaction,
) -> Vec<GenerateResult> {
    let runner_workspace = WorkspaceInfo {
        root_dir: workspace.root_dir.clone(),
        target_dir: workspace.target_dir.clone(),
        crates: crates.to_vec(),
    };

    let executor = match InventoryExecutor::prepare(&runner_workspace) {
        Ok(executor) => executor,
        Err(error) => return inventory_error_results(crates, &error),
    };
    plan_and_commit(
        &executor,
        crates,
        action,
        force_run,
        show_progress,
        additional_transaction,
    )
}

pub(crate) fn inventory_error_results(
    crates: &[CrateInfo],
    error: &anyhow::Error,
) -> Vec<GenerateResult> {
    crates
        .iter()
        .map(|krate| {
            GenerateResult::failure(
                krate.name.clone(),
                std::time::Duration::ZERO,
                format!("{error:#}"),
            )
        })
        .collect()
}

pub(crate) fn plan_and_commit(
    executor: &InventoryExecutor<'_>,
    crates: &[CrateInfo],
    action: &GenerationAction,
    force_run: bool,
    show_progress: bool,
    additional_transaction: es_fluent_runner::FileTransaction,
) -> Vec<GenerateResult> {
    let pb = if show_progress {
        ui::Ui::create_progress_bar(crates.len() as u64, "Processing crates...")
    } else {
        indicatif::ProgressBar::hidden()
    };

    let planned = crates
        .iter()
        .map(|krate| {
            let result = executor.plan_generation_action(krate, action, force_run);
            pb.inc(1);
            result
        })
        .collect::<Vec<_>>();
    let (mut results, transactions): (Vec<_>, Vec<_>) = planned.into_iter().unzip();

    if action.is_dry_run() {
        return results;
    }

    if results.iter().any(|result| result.error.is_some()) {
        // The entire transaction is skipped, including successfully planned changes.
        for result in &mut results {
            result.changed = false;
        }
        return results;
    }

    let mut transaction = additional_transaction;
    let transaction_result = transactions
        .into_iter()
        .try_for_each(|planned| transaction.extend(planned))
        .and_then(|()| transaction.commit().map(|_| ()));
    if let Err(error) = transaction_result {
        let message = format!("transaction failed: {error}");
        for result in &mut results {
            result.error = Some(message.clone());
            result.changed = false;
        }
    }

    results
}
