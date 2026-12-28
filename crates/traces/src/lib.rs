//! Reads what Skyrim, SKSE, crash loggers, Windows, Steam and modding tools leave behind.
//!
//! - Text or bytes go in, plain structures come out. Nothing here opens a file, knows a profile or
//!   decides which mod is at fault.
//! - Everything is untrusted. Lines, values and lists have limits, and a damaged or cut file still
//!   gives what can be read.
//! - Programs write local time without a time zone. It stays as they wrote it.
//! - `log` reads long logs piece by piece. All other readers take a file in one piece.
pub mod clean;
pub mod crash;
pub mod dump;
pub mod log;
pub mod skse;
pub mod steam;
mod text;
pub mod wer;

pub use text::Level;
