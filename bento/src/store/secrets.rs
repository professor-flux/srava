//! The secret store (design §6, I4): name → value in bento's home, one
//! owner-only JSON file. No function here returns a value to a caller of
//! the protocol; `load` is for the launch step.

use crate::contract::error::Error;
use crate::contract::names::EnvName;
use crate::contract::protocol::SecretValue;
use crate::store::fsx::write_atomic;
use crate::store::home::Home;
use crate::store::lock::HomeLock;
use std::collections::BTreeMap;
use std::io::ErrorKind;

type Store = BTreeMap<EnvName, SecretValue>;

pub fn load(home: &Home) -> Result<Store, Error> {
    let path = home.secrets_file();
    match std::fs::read(&path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Store::new()),
        Err(e) => Err(Error::io(e)),
        // serde_json's own Display can quote the offending value (e.g. a
        // type-mismatch error echoes it), so build the detail from the
        // line and column alone, never from `e` itself.
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| {
            Error::io(format!(
                "{}: not valid secrets JSON at line {}, column {}",
                path.display(),
                e.line(),
                e.column()
            ))
        }),
    }
}

pub fn names(home: &Home) -> Result<Vec<EnvName>, Error> {
    Ok(load(home)?.into_keys().collect())
}

pub fn set(lock: &HomeLock, name: EnvName, value: SecretValue) -> Result<(), Error> {
    let home = lock.home();
    let mut store = load(home)?;
    store.insert(name, value);
    save(home, &store)
}

/// Removing a name that is not set succeeds.
pub fn delete(lock: &HomeLock, name: &EnvName) -> Result<(), Error> {
    let home = lock.home();
    let mut store = load(home)?;
    store.remove(name);
    save(home, &store)
}

fn save(home: &Home, store: &Store) -> Result<(), Error> {
    let bytes = serde_json::to_vec(store).map_err(Error::io)?;
    write_atomic(&home.secrets_file(), &bytes, 0o600).map_err(Error::io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::names::AbsPath;
    use std::os::unix::fs::PermissionsExt;

    fn home(dir: &tempfile::TempDir) -> Home {
        Home::at(AbsPath::parse(dir.path().join("b").to_str().unwrap()).unwrap())
    }

    fn name(n: &str) -> EnvName {
        EnvName::parse(n).unwrap()
    }

    #[test]
    fn no_file_means_no_secrets() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(load(&home(&tmp)).unwrap().is_empty());
        assert!(names(&home(&tmp)).unwrap().is_empty());
    }

    #[test]
    fn set_then_list_names_then_delete() {
        let tmp = tempfile::tempdir().unwrap();
        let h = home(&tmp);
        let lock = HomeLock::acquire(&h).unwrap();
        set(&lock, name("B_TOKEN"), SecretValue::from("b".to_owned())).unwrap();
        set(&lock, name("A_TOKEN"), SecretValue::from("a".to_owned())).unwrap();
        set(&lock, name("A_TOKEN"), SecretValue::from("a2".to_owned())).unwrap();
        assert_eq!(names(&h).unwrap(), [name("A_TOKEN"), name("B_TOKEN")]);
        assert_eq!(load(&h).unwrap()[&name("A_TOKEN")].expose(), "a2");
        delete(&lock, &name("A_TOKEN")).unwrap();
        delete(&lock, &name("NEVER_SET")).unwrap();
        assert_eq!(names(&h).unwrap(), [name("B_TOKEN")]);
    }

    #[test]
    fn a_write_lands_in_the_locks_home() {
        let tmp = tempfile::tempdir().unwrap();
        let h = home(&tmp);
        let lock = HomeLock::acquire(&h).unwrap();
        set(&lock, name("K"), SecretValue::from("v".to_owned())).unwrap();
        assert_eq!(names(&h).unwrap(), [name("K")]);
    }

    #[test]
    fn secrets_file_is_owner_only() {
        let tmp = tempfile::tempdir().unwrap();
        let h = home(&tmp);
        let lock = HomeLock::acquire(&h).unwrap();
        set(&lock, name("K"), SecretValue::from("v".to_owned())).unwrap();
        delete(&lock, &name("K")).unwrap();
        let mode = std::fs::metadata(h.secrets_file())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn a_corrupt_file_is_an_io_error_that_does_not_quote_it() {
        let tmp = tempfile::tempdir().unwrap();
        let h = home(&tmp);
        h.ensure().unwrap();
        std::fs::write(h.secrets_file(), "{\"K\": \"sekrit-value\"").unwrap();
        match load(&h) {
            Err(Error::Io { detail }) => assert!(!detail.contains("sekrit"), "{detail}"),
            other => panic!("{other:?}"),
        }
    }

    /// A value of the wrong type makes serde_json quote it in its own
    /// `Display` ("invalid type: integer `123456789`, expected a string");
    /// that quoted value must not reach `Error`'s `Display`, `Debug` or the
    /// RPC reply it becomes.
    #[test]
    fn a_type_mismatch_does_not_echo_the_value_either() {
        let tmp = tempfile::tempdir().unwrap();
        let h = home(&tmp);
        h.ensure().unwrap();
        for bad in ["{\"K\":123456789}", "{\"K\":true}", "{\"K\":{}}"] {
            std::fs::write(h.secrets_file(), bad).unwrap();
            let marker = "123456789";
            match load(&h) {
                Err(ref e @ Error::Io { ref detail }) => {
                    assert!(!detail.contains(marker), "{detail}");
                    assert!(!format!("{e}").contains(marker), "{e}");
                    assert!(!format!("{e:?}").contains(marker), "{e:?}");
                }
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn set_fixes_an_existing_files_mode() {
        let tmp = tempfile::tempdir().unwrap();
        let h = home(&tmp);
        h.ensure().unwrap();
        std::fs::write(h.secrets_file(), "{}").unwrap();
        std::fs::set_permissions(h.secrets_file(), std::fs::Permissions::from_mode(0o644)).unwrap();
        let lock = HomeLock::acquire(&h).unwrap();
        set(&lock, name("K"), SecretValue::from("v".to_owned())).unwrap();
        let mode = std::fs::metadata(h.secrets_file())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
