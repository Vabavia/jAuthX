//! Local macOS file key. The readable accounts item has a separate lifecycle.
use crate::model::{random, read_limited, unseal, Result, LIMIT};
use std::{fs, io::ErrorKind, path::Path};
use zeroize::Zeroizing;

type Key = Zeroizing<[u8; 32]>;
const INVALID: &str = "Cannot verify the existing file vault and its key.";
const MISSING: &str = "Restore the original accounts file and key before saving.";
const ACCESS: &str = "Cannot store or verify the local file key in macOS Keychain.";
const CONFLICT: &str = "The file key differs from the key in macOS Keychain.";

#[cfg(target_os = "macos")]
pub(super) fn file_key(dir: &Path, create: bool) -> Result<Key> {
    extern "C" {
        fn jx_file_key_read(out: *mut u8, n: usize) -> i32;
        fn jx_file_key_add(bytes: *const u8, n: usize) -> i32;
    }
    resolve(
        dir,
        create,
        || {
            let mut key = Zeroizing::new([0; 32]);
            // Both calls finish synchronously and require exactly 32 bytes.
            match unsafe { jx_file_key_read(key.as_mut_ptr(), key.len()) } {
                0 => Ok(Some(key)),
                1 => Ok(None),
                _ => Err(ACCESS),
            }
        },
        |key| match unsafe { jx_file_key_add(key.as_ptr(), key.len()) } {
            0 => Ok(()),
            _ => Err(ACCESS),
        },
    )
}

// A dangling link, unreadable path or unexpected directory is never "absent".
fn regular(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        _ => Err(INVALID),
    }
}

fn require_empty(dir: &Path) -> Result<()> {
    if regular(&dir.join("accounts"))? || regular(&dir.join("key"))? {
        return Err(MISSING);
    }
    for item in fs::read_dir(dir).map_err(|_| INVALID)? {
        let name = item.map_err(|_| INVALID)?.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("accounts") && name.ends_with(".bak") {
            return Err(MISSING);
        }
    }
    Ok(())
}

fn resolve(
    dir: &Path,
    create: bool,
    mut read: impl FnMut() -> Result<Option<Key>>,
    add: impl FnOnce(&[u8; 32]) -> Result<()>,
) -> Result<Key> {
    if !fs::symlink_metadata(dir).map_err(|_| INVALID)?.is_dir() {
        return Err(INVALID);
    }
    let path = dir.join("key");
    let accounts = dir.join("accounts");
    let has_accounts = regular(&accounts)?;
    if !regular(&path)? {
        if has_accounts {
            // The caller authenticates the ciphertext with this key.
            return read()?.ok_or(MISSING);
        }
        if !create {
            return Err(MISSING);
        }
        require_empty(dir)?;
        let key = match read()? {
            Some(key) => key, // A previous first save stopped after SecItemAdd.
            None => {
                let key = Zeroizing::new(random::<32>()?);
                add(&key)?;
                if read()?.as_ref() != Some(&key) {
                    return Err(ACCESS);
                }
                key
            }
        };
        require_empty(dir)?;
        return Ok(key);
    }

    // Never guess whether a stray key belongs to a backup. Use the current
    // authenticated accounts file as proof before touching either store.
    if !has_accounts {
        return Err(MISSING);
    }
    let legacy = read_limited(&path, 32)?;
    let key: Key = Zeroizing::new(legacy.as_slice().try_into().map_err(|_| INVALID)?);
    let original = read_limited(&accounts, LIMIT + 4096)?;
    let mut encrypted = original.clone();
    if unseal(&key, &mut encrypted, 16)?.pin.trim().is_empty() {
        return Err(INVALID);
    }
    drop(encrypted);
    match read()? {
        Some(existing) if existing != key => return Err(CONFLICT),
        Some(_) => {} // Resume a migration interrupted after SecItemAdd.
        None => add(&key)?,
    }
    if read()?.as_ref() != Some(&key) {
        return Err(ACCESS);
    }
    // Keychain authorization can take time. Leave any changed files alone.
    if !regular(&accounts)?
        || read_limited(&accounts, LIMIT + 4096)? != original
        || !regular(&path)?
        || read_limited(&path, 32)? != legacy
    {
        return Err(INVALID);
    }
    fs::remove_file(path).map_err(|_| "Cannot remove the old local key file.")?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{sample, seal};
    use std::cell::Cell;

    const OLD: [u8; 32] = [7; 32];

    fn legacy() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let data = seal(&OLD, &[1; 16], sample().encode(false).unwrap()).unwrap();
        fs::write(dir.path().join("accounts"), data).unwrap();
        fs::write(dir.path().join("key"), OLD).unwrap();
        dir
    }

    fn no_add(_: &[u8; 32]) -> Result<()> {
        panic!("unexpected Keychain write")
    }

    #[test]
    fn new_profile_only_writes_to_keychain() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let stored = Cell::new(None);
        let get = || Ok(stored.get().map(Zeroizing::new));
        assert!(resolve(dir, false, get, no_add).is_err());
        assert!(resolve(dir, true, || Err(ACCESS), no_add).is_err());
        assert!(resolve(dir, true, get, |_| Ok(())).is_err()); // Missing readback.
        let key = resolve(dir, true, get, |key| {
            stored.set(Some(*key));
            Ok(())
        })
        .unwrap();
        assert!(stored.get() == Some(*key));
        assert!(resolve(dir, true, get, no_add).unwrap() == key);
        assert!(!dir.join("key").exists());
    }

    #[test]
    fn migrate_without_rewriting_the_vault() {
        let tmp = legacy();
        let dir = tmp.path();
        let path = dir.join("key");
        let original = fs::read(dir.join("accounts")).unwrap();
        let stored = Cell::new(None);
        let get = || Ok(stored.get().map(Zeroizing::new));
        let key = resolve(dir, false, get, |key| {
            assert!(path.exists());
            stored.set(Some(*key));
            Ok(())
        })
        .unwrap();
        assert!(*key == OLD && stored.get() == Some(OLD));
        assert!(!path.exists());
        assert!(fs::read(dir.join("accounts")).unwrap() == original);
        assert!(resolve(dir, false, get, no_add).unwrap() == key);
        assert!(resolve(dir, true, || Ok(None), no_add).is_err());
        // Restart after a successful add but before removing the legacy file.
        fs::write(&path, OLD).unwrap();
        assert!(resolve(dir, false, get, no_add).unwrap() == key);
        assert!(!path.exists());
    }

    #[test]
    fn preserve_legacy_on_conflict_access_error_or_failed_verification() {
        let tmp = legacy();
        let dir = tmp.path();
        assert!(resolve(dir, false, || Ok(Some(Zeroizing::new([9; 32]))), no_add).is_err());
        assert!(resolve(dir, false, || Err(ACCESS), no_add).is_err());
        assert!(resolve(dir, false, || Ok(None), |_| Err(ACCESS)).is_err());
        for reply in [Err(ACCESS), Ok(None), Ok(Some(Zeroizing::new([9; 32])))] {
            let mut reads = [Ok(None), reply].into_iter();
            assert!(resolve(dir, false, || reads.next().unwrap(), |_| Ok(())).is_err());
            assert!(fs::read(dir.join("key")).unwrap() == OLD);
        }
    }

    #[test]
    fn preserve_replaced_files_during_authorization() {
        for name in ["key", "accounts"] {
            let tmp = legacy();
            let dir = tmp.path();
            let mut reads = [None, Some(Zeroizing::new(OLD))].into_iter();
            let result = resolve(
                dir,
                false,
                || Ok(reads.next().unwrap()),
                |_| {
                    fs::write(dir.join(name), [8; 32]).unwrap();
                    Ok(())
                },
            );
            assert!(result.is_err());
            assert!(fs::read(dir.join(name)).unwrap() == [8; 32]);
            assert!(dir.join("key").exists());
        }
    }

    #[test]
    fn reject_bad_keys_damaged_accounts_and_orphaned_backups() {
        let tmp = legacy();
        let dir = tmp.path();
        let key = dir.join("key");
        let accounts = dir.join("accounts");
        let reject = || assert!(resolve(dir, true, || Ok(None), no_add).is_err());
        for bad in [&[7; 31][..], &[7; 33], &[8; 32]] {
            fs::write(&key, bad).unwrap();
            reject();
            assert!(fs::read(&key).unwrap() == bad);
        }
        fs::write(&key, OLD).unwrap();
        let backup = dir.join("accounts-1234.bak");
        fs::rename(&accounts, &backup).unwrap();
        fs::write(&accounts, [0; 64]).unwrap();
        reject();
        fs::remove_file(&accounts).unwrap();
        reject();
        assert!(fs::read(&key).unwrap() == OLD);
        fs::remove_file(&key).unwrap();
        reject();
        assert!(backup.exists());
    }
}
