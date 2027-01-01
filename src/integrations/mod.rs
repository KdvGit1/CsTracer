pub mod discord;
pub mod dpapi;
pub mod faceit;
pub mod steam;
pub mod steam_qr;
pub mod watcher;

pub use dpapi::{is_protected_secret, protect_secret, unprotect_or_passthrough, unprotect_secret};
pub use watcher::{
    default_managed_demos_dir, discover_local_demos, enforce_retention, is_valid_cs2_demo,
    DEMO_MAGIC,
};
