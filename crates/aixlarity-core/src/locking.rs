//! Exclusive access for short read-modify-replace operations. These locks
//! live beside the data so replacing the data never replaces its lock.

use std::fs::{File, TryLockError};
use std::io;
use std::path::Path;
use std::time::Duration;

pub(crate) fn update_lock(path: &Path) -> io::Result<File> {
    let file = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    // Some NFS clients take minutes to wake a queue of blocking waiters for
    // millisecond writes. Retry briefly, then let the OS queue longer waits.
    // Neither path proceeds until it holds the same exclusive file lock.
    for attempt in 0..20 {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::Error(error)) => return Err(error),
            Err(TryLockError::WouldBlock) => {
                std::thread::sleep(Duration::from_millis(1 << attempt.min(5)));
            }
        }
    }
    file.lock()?;
    Ok(file)
}
