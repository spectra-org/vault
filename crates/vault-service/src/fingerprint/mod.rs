//! Fingerprint unlock (decision 171, V-A with FV2): the service keeps an
//! account's user key after an interactive unlock (`held`) and releases it
//! when fprintd, asked by the service itself (`reader`), says one of this
//! user's fingers matched. The sheets only show the state (`flow`).

pub mod flow;
pub mod fprintd;
pub mod held;
pub mod reader;

#[cfg(test)]
mod fake;
#[cfg(test)]
mod reader_tests;

pub use held::{HeldKeys, Why};
pub use reader::{Event, Fprintd, NoReader, Reader};
#[cfg(test)]
pub(crate) mod driven;
#[cfg(test)]
mod flow_tests;
#[cfg(test)]
mod silent_tests;
