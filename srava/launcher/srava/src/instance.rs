//! One srava (`launcher/docs/design.md` §2): a second started while one runs
//! exits at once and changes nothing.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;

/// The one-srava lock, held until this is dropped.
///
/// Released by an explicit unlock, not by closing the file: the lock belongs
/// to the open file, and a child spawned by any thread holds a copy of it
/// until that child execs, so a close alone can leave it held.
#[derive(Debug)]
pub(crate) struct Instance(File);

impl Drop for Instance {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// Whether this is the only srava, held for as long as the returned guard is.
///
/// A second would watch the same chords, and both would capture the screen
/// and open the microphone for one press. The lock is a file in the
/// person's own cache directory, where no other account can reach it, and
/// the operating system releases it however this process ends.
/// `Err(WouldBlock)` is another srava holding it.
pub(crate) fn one_instance(dir: &Path) -> io::Result<Instance> {
    std::fs::create_dir_all(dir)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("srava.lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(Instance(file)),
        Err(TryLockError::WouldBlock) => Err(io::ErrorKind::WouldBlock.into()),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::one_instance;

    /// A second srava finds the first's lock, and the lock goes with the
    /// file that holds it.
    #[test]
    fn one_instance_a_second_srava_finds_the_lock() {
        let dir = std::env::temp_dir().join(format!("srava-lock-test-{}", std::process::id()));
        let first = one_instance(&dir).expect("the first takes it");
        let second = one_instance(&dir).expect_err("a second is refused");
        assert_eq!(second.kind(), std::io::ErrorKind::WouldBlock);
        drop(first);
        drop(one_instance(&dir).expect("free once the first is gone"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The lock goes with the guard even while a copy of its file lives on:
    /// a child spawned by any thread holds one until it execs, and the lock
    /// belongs to the open file, not the descriptor.
    #[test]
    fn one_instance_the_lock_goes_with_the_guard_though_a_copy_lives_on() {
        let dir = std::env::temp_dir().join(format!("srava-lock-copy-test-{}", std::process::id()));
        let first = one_instance(&dir).expect("the first takes it");
        let copy = first
            .0
            .try_clone()
            .expect("a copy, as a spawned child holds");
        drop(first);
        drop(one_instance(&dir).expect("free once the first is gone"));
        drop(copy);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
