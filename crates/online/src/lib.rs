//! Everything in Atrium that uses the internet, which is nothing until the user asks for it.
mod api;
mod downloads;
#[cfg(any(windows, test))]
mod handler;
mod http;
mod issues;
mod key;
mod links;
mod pieces;
mod speed;
#[cfg(test)]
mod tests;
mod updates;

pub use api::{
    Account, Api, CollectionPage, FileUpdate, Files, Limits, ModFile, ModPage, Revision,
};
pub use downloads::{md5, Details, Download, Downloads, Event, Ready, Speed, State, NO_MOD};
pub use http::fetch;
pub use issues::{Inbox, Refused};
pub use links::{handles_links, parse_link, set_handles_links, Link, Pass};
pub use updates::check_updates;

use atrium_storage::Failure;
type Result<T> = std::result::Result<T, Failure>;

/// Nexus Mods wants to know the version of Atrium with each request.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
