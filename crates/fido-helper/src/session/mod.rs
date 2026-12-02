//! One virtual key per user: the table of live sessions and the relay rules.

pub mod hub;
pub mod relay;
#[cfg(test)]
mod tests;

use std::io;
use std::os::fd::RawFd;

/// Port: one user's connection. Dropping it closes it.
pub trait Client {
    /// For poll(): readable on a datagram or hang-up.
    fn fd(&self) -> RawFd;
    /// Sends one 64-byte report (never blocks; a full queue drops it).
    fn send(&mut self, report: &[u8; 64]) -> io::Result<()>;
    /// The next datagram; None on hang-up.
    fn recv(&mut self) -> io::Result<Option<Vec<u8>>>;
}
