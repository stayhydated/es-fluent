//! Examples of fixed namespace routes within a package-local domain.

pub mod file_examples;
pub mod literals;
pub mod user;

pub use file_examples::{Dialog, Status, StatusVariants};
pub use literals::{Button, GenderLabel, LoginForm};
pub use user::{FolderStatus, FolderUserProfile, Gender, UserProfile};
