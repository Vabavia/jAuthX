//! Default profile. Only ciphertext, salts, nonces and the wrapped data key
//! reach disk. The editor verifier is session-local and never the data key.
use crate::model::{
    derive, new_pin, open_bytes, random, read_limited, seal, unseal, write_private, Result, Vault,
    LIMIT,
};
use ring::digest::{digest, Digest, SHA256};
use std::{fs, io::ErrorKind, path::Path};
use zeroize::Zeroizing;

// JXV1: magic | KDF salt | wrap nonce | wrapped 32-byte key + tag |
//       data nonce | encrypted account list + tag. Both headers are AAD.
const MAGIC: &[u8; 4] = b"JXV\x01";
const WRAP_HEADER: usize = 4 + 16 + 12;
const ENVELOPE: usize = WRAP_HEADER + 32 + 16;
const HEADER: usize = ENVELOPE + 12;
const WRONG: &str = "Incorrect PIN or damaged vault.";
const CHANGED: &str = "Vault changed. Reopen jAuthX before saving.";
const INVALID: &str = "Cannot read this vault. No data was replaced.";

struct Session {
    key: Zeroizing<[u8; 32]>,
    envelope: [u8; ENVELOPE],
}

impl Session {
    fn create(pin: &str) -> Result<Self> {
        let mut header = random::<WRAP_HEADER>()?;
        header[..4].copy_from_slice(MAGIC);
        let wrapping = derive(pin, &header[4..20]);
        let key = Zeroizing::new(random::<32>()?);
        let wrapped = seal(&wrapping, &header, Zeroizing::new(key.to_vec()))?;
        let envelope = wrapped.try_into().map_err(|_| INVALID)?;
        Ok(Self { key, envelope })
    }

    fn unwrap(pin: &str, envelope: [u8; ENVELOPE]) -> Result<Self> {
        let wrapping = derive(pin, &envelope[4..20]);
        let mut buf = Zeroizing::new(envelope);
        let raw = open_bytes(&wrapping, &mut *buf, WRAP_HEADER).map_err(|_| WRONG)?;
        let key = Zeroizing::new(raw.try_into().map_err(|_| WRONG)?);
        Ok(Self { key, envelope })
    }

    fn encrypt(&self, vault: &Vault) -> Result<Vec<u8>> {
        let mut header = [0; HEADER];
        header[..ENVELOPE].copy_from_slice(&self.envelope);
        header[ENVELOPE..].copy_from_slice(&random::<12>()?);
        // Use the PIN-free serialization shared with encrypted transfers.
        seal(&self.key, &header, vault.encode(true)?)
    }
}

#[derive(Default)]
pub struct Protected {
    saved: Option<Digest>,
    dormant: bool,
    current: Option<Session>,
    // Keep the old key active until Save commits the entire new envelope.
    pending: Option<(Zeroizing<String>, Session)>,
}

fn read(dir: &Path) -> Result<Option<Zeroizing<Vec<u8>>>> {
    let file = dir.join("accounts");
    match fs::symlink_metadata(&file) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Ok(m) if m.is_file() => (),
        _ => return Err(INVALID),
    }
    let bytes = read_limited(&file, LIMIT + HEADER)?;
    if bytes.len() <= HEADER + 16 || !bytes.starts_with(MAGIC) {
        return Err(INVALID);
    }
    Ok(Some(bytes))
}

impl Protected {
    pub fn open(dir: &Path) -> Result<Self> {
        // A misplaced legacy vault is never a fresh profile or a fallback.
        if !matches!(fs::symlink_metadata(dir.join("key")), Err(e) if e.kind() == ErrorKind::NotFound)
        {
            return Err(INVALID);
        }
        let saved = read(dir)?.map(|b| digest(&SHA256, &b));
        Ok(Self {
            saved,
            ..Self::default()
        })
    }

    pub fn locked(&self) -> bool {
        !self.dormant && self.saved.is_some() && self.current.is_none()
    }

    pub fn use_keychain(&mut self) {
        self.pending = None;
        self.current = None;
        self.dormant = true;
    }

    pub fn check(&self, dir: &Path) -> Result<()> {
        self.check_disk(dir).map(|_| ())
    }

    fn check_disk(&self, dir: &Path) -> Result<Option<Zeroizing<Vec<u8>>>> {
        let bytes = read(dir)?;
        let hash = bytes.as_ref().map(|b| digest(&SHA256, b));
        if hash.as_ref().map(AsRef::as_ref) != self.saved.as_ref().map(AsRef::as_ref) {
            return Err(CHANGED);
        }
        Ok(bytes)
    }

    pub fn unlock(&mut self, dir: &Path, pin: &str) -> Result<Vault> {
        if !self.locked() || pin.trim().is_empty() {
            return Err(WRONG);
        }
        let mut bytes = self.check_disk(dir)?.ok_or(CHANGED)?;
        let envelope = bytes[..ENVELOPE].try_into().map_err(|_| INVALID)?;
        let session = Session::unwrap(pin, envelope)?;
        let mut vault = unseal(&session.key, &mut bytes, HEADER).map_err(|_| WRONG)?;
        if !vault.pin.is_empty() {
            return Err(INVALID);
        }
        vault.pin = new_pin(pin)?;
        self.current = Some(session);
        Ok(vault)
    }

    pub fn stage(&mut self, pin: &str) -> Result<String> {
        if self.locked() {
            return Err("Unlock the vault first.");
        }
        if pin.trim().chars().count() < 8 {
            return Err("Use at least 8 characters.");
        }
        let verifier = new_pin(pin)?;
        self.pending = Some((Zeroizing::new(verifier.clone()), Session::create(pin)?));
        Ok(verifier)
    }

    pub fn discard(&mut self) {
        self.pending = None;
    }

    pub fn save(&mut self, dir: &Path, old: &Vault, new: &Vault) -> Result<()> {
        if self.locked() || new.pin.is_empty() {
            return Err("Unlock the vault or set a PIN first.");
        }
        let session = match (&self.pending, &self.current) {
            (Some((pin, key)), _) if **pin == new.pin => key,
            (None, Some(key)) if old.pin == new.pin => key,
            _ => return Err("Set the PIN again before saving."),
        };
        let bytes = session.encrypt(new)?;
        let mut test = Zeroizing::new(bytes.clone());
        let check = unseal(&session.key, &mut test, HEADER)?;
        if !check.pin.is_empty() || check.rows != new.rows {
            return Err("Vault verification failed.");
        }
        let prior = self.check_disk(dir)?;
        if self.dormant {
            if let Some(previous) = prior {
                super::store::backup(dir, &previous)?;
            }
        }
        write_private(&dir.join("accounts"), &bytes, self.saved.is_some())?;
        if read(dir)?.as_deref().map(Vec::as_slice) != Some(bytes.as_slice()) {
            return Err("Vault verification failed. Reopen jAuthX.");
        }
        if let Some((_, next)) = self.pending.take() {
            self.current = Some(next);
        }
        self.saved = Some(digest(&SHA256, &bytes));
        self.dormant = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::{matches, sample},
        State,
    };
    const PIN: &str = "00001234";
    const SECOND: &str = "секретная фраза 27";

    #[test]
    fn setup_lock_cancel_and_rotate() {
        let dir = tempfile::tempdir().unwrap();
        let open = || State::open_test(dir.path()).unwrap();
        let path = dir.path().join("accounts");
        let mut s = open();
        assert!(s.needs_setup() && !s.locked());
        for bad in ["", "   ", "1234567", "  1234567  "] {
            assert!(s.stage_pin(bad).is_err());
        }
        let mut draft = sample();
        assert!(s.save(draft.clone(), false).is_err());
        draft.pin = s.stage_pin(PIN).unwrap();
        s.discard_pin();
        assert!(s.save(draft.clone(), false).is_err());
        assert!(!path.exists());
        draft.pin = s.stage_pin(PIN).unwrap();
        assert!(s.save(draft.clone(), true).is_err());
        s.save(draft.clone(), false).unwrap();
        let saved = fs::read(&path).unwrap();
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        let key = &s.store.protected.current.as_ref().unwrap().key;
        for item in [
            PIN.as_bytes(),
            draft.pin.as_bytes(),
            draft.rows[0].secret.as_bytes(),
            draft.rows[0].name.as_bytes(),
            key.as_slice(),
        ] {
            assert!(!saved.windows(item.len()).any(|part| part == item));
        }
        let mut next = open();
        assert!(next.locked() && !next.needs_setup() && next.vault.rows.is_empty());
        assert!(next.unlock("incorrect").is_err());
        assert!(next.stage_pin(SECOND).is_err());
        assert!(next.save(draft.clone(), false).is_err());
        assert!(next.locked() && next.vault.rows.is_empty());
        next.unlock(PIN).unwrap();
        assert!(next.vault.rows == draft.rows && matches(&next.vault.pin, PIN));
        let mut changed = next.vault.clone();
        changed.pin = next.stage_pin(SECOND).unwrap();
        next.discard_pin();
        assert!(next.save(changed.clone(), false).is_err());
        assert!(fs::read(&path).unwrap() == saved);
        let unchanged = next.vault.clone();
        next.save(unchanged, false).unwrap();
        let updated = fs::read(&path).unwrap();
        assert!(updated[..ENVELOPE] == saved[..ENVELOPE]);
        assert!(updated[ENVELOPE..HEADER] != saved[ENVELOPE..HEADER]);
        assert!(s.save(draft.clone(), false).is_err()); // stale editor
        changed.pin = next.stage_pin(SECOND).unwrap();
        next.save(changed, false).unwrap();
        assert!(fs::read(&path).unwrap()[..ENVELOPE] != saved[..ENVELOPE]);
        let mut rotated = open();
        assert!(rotated.unlock(PIN).is_err());
        rotated.unlock(SECOND).unwrap();
        assert!(rotated.vault.rows == draft.rows);
        assert!(matches(&rotated.vault.pin, SECOND));
    }

    #[test]
    fn corrupt_or_foreign_profile_never_falls_back_to_setup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("accounts");
        let open = || State::open_test(dir.path());
        let mut s = open().unwrap();
        let mut v = sample();
        v.pin = s.stage_pin(PIN).unwrap();
        s.save(v, false).unwrap();
        let original = fs::read(&path).unwrap();
        for offset in [4, WRAP_HEADER, ENVELOPE, HEADER, original.len() - 1] {
            let mut broken = original.clone();
            broken[offset] ^= 1;
            fs::write(&path, &broken).unwrap();
            let mut locked = open().unwrap();
            assert!(locked.unlock(PIN).is_err());
            assert!(locked.locked() && locked.vault.rows.is_empty());
            assert!(fs::read(&path).unwrap() == broken);
        }
        for foreign in [
            &original[..0],
            &original[..HEADER],
            b"JAX\x01".as_slice(),
            b"foreign",
        ] {
            fs::write(&path, foreign).unwrap();
            assert!(open().is_err());
        }
        fs::write(&path, &original).unwrap();
        fs::write(dir.path().join("use-keychain"), b"1").unwrap();
        assert!(open().is_err());
        fs::remove_file(dir.path().join("use-keychain")).unwrap();
        fs::write(dir.path().join("key"), [0; 32]).unwrap();
        assert!(open().is_err());
    }
}
