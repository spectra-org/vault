//! One service per socket (105, as home): a file lock next to the socket
//! decides; a socket that answers means one runs already.

use std::path::{Path, PathBuf};
use std::time::Duration;

use spectra_rt::net::{UnixListener, UnixStream};

pub struct Bound {
    pub listener: UnixListener,
    path: Option<PathBuf>,
    _lock: std::fs::File,
}

impl Drop for Bound {
    fn drop(&mut self) {
        self.release();
    }
}

impl Bound {
    /// Takes the socket file away now (quitting): new clients and a new
    /// service no longer find this one; the lock stays until the drop.
    pub fn release(&mut self) {
        if let Some(p) = self.path.take() {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// `None`: another service has it.
pub async fn claim(sock: &Path) -> std::io::Result<Option<Bound>> {
    use std::os::unix::fs::PermissionsExt;
    if let Some(d) = sock.parent() {
        std::fs::create_dir_all(d)?;
    }
    if UnixStream::connect(sock).await.is_ok() {
        return Ok(None);
    }
    let mut lock_path = sock.as_os_str().to_owned();
    lock_path.push(".lock");
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)?;
    for _ in 0..30 {
        if rustix::fs::flock(&lock, rustix::fs::FlockOperation::NonBlockingLockExclusive).is_ok() {
            // Ours: a file left there is a dead service's.
            let _ = std::fs::remove_file(sock);
            let listener = UnixListener::bind(sock)?;
            std::fs::set_permissions(sock, std::fs::Permissions::from_mode(0o600))?;
            return Ok(Some(Bound {
                listener,
                path: Some(sock.to_path_buf()),
                _lock: lock,
            }));
        }
        spectra_rt::time::sleep(Duration::from_millis(100)).await;
    }
    Ok(None)
}
