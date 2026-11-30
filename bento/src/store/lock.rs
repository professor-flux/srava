//! The exclusive lock every mutating request holds on bento's home
//! (design §10). A function that writes a path inside bento's home takes
//! `&HomeLock` and gets its paths from `HomeLock::home` (`Home::ensure` is
//! the one bootstrap exception; see `docs/conventions.md`).

use crate::contract::error::Error;
use crate::store::home::Home;
use std::fs::{File, OpenOptions, TryLockError};
use std::os::unix::fs::OpenOptionsExt;

/// Held until dropped; closing the file releases the lock. It carries the
/// home it locks, so a writer that takes only the lock and gets every path
/// from it cannot write under one home's lock into another; a writer that
/// also took a `&Home` would compile, and the convention forbids it.
#[derive(Debug)]
pub struct HomeLock {
    _file: File,
    home: Home,
}

impl HomeLock {
    /// Takes the lock without waiting: `Busy` if another holder has it.
    pub fn acquire(home: &Home) -> Result<HomeLock, Error> {
        home.ensure().map_err(Error::io)?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(home.lock_file())
            .map_err(Error::io)?;
        match file.try_lock() {
            Ok(()) => Ok(HomeLock {
                _file: file,
                home: home.clone(),
            }),
            Err(TryLockError::WouldBlock) => Err(Error::Busy {}),
            Err(TryLockError::Error(e)) => Err(Error::io(e)),
        }
    }

    pub fn home(&self) -> &Home {
        &self.home
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::names::AbsPath;

    fn home(dir: &tempfile::TempDir) -> Home {
        Home::at(AbsPath::parse(dir.path().join("b").to_str().unwrap()).unwrap())
    }

    #[test]
    fn a_second_holder_is_busy_until_the_first_drops() {
        let tmp = tempfile::tempdir().unwrap();
        let h = home(&tmp);
        let first = HomeLock::acquire(&h).unwrap();
        assert_eq!(HomeLock::acquire(&h).err(), Some(Error::Busy {}));
        drop(first);
        assert!(HomeLock::acquire(&h).is_ok());
    }

    #[test]
    fn the_lock_carries_the_home_it_was_taken_on() {
        let tmp = tempfile::tempdir().unwrap();
        let h = home(&tmp);
        let lock = HomeLock::acquire(&h).unwrap();
        assert_eq!(lock.home(), &h);
    }
}
