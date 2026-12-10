//! FTL planning from Cargo's derive inventory export.

pub mod cache;
mod execution;
mod runner;
#[cfg(test)]
mod templates;

pub(crate) use execution::InventoryExecutor;
pub use runner::acquire_monolithic_runner_lock;
#[cfg(test)]
pub use runner::prepare_monolithic_runner_crate;
pub(crate) use runner::run_inventory_rustc_wrapper;
