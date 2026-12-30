use crate::keychain::{self, Service};
use crate::model::*;
use std::path::Path;
use std::{fs, path::PathBuf};
#[cfg(feature = "nostartpin")]
use zeroize::Zeroizing;
pub struct Store {
    pub dir: PathBuf,
    pub demo: bool,
    keychain: Option<Service>,
    allow_keychain: bool,
    #[cfg(not(feature = "nostartpin"))]
    pub protected: crate::protected::Protected,
}
const IO: &str = "Cannot access the local vault.";
const CHANGED: &str = "Storage changed. Reopen jAuthX before saving.";
const SHARED: &[u8] = b"com.vabavia.jauthx/accounts-v3";

fn marker_service(dir: &Path) -> Result<Option<Service>> {
    let marker = dir.join("use-keychain");
    if !marker.try_exists().map_err(|_| IO)? {
        return Ok(None);
    }
    if marker.is_symlink() || !marker.is_file() {
        return Err(IO);
    }
    match read_limited(&marker, 64)?.as_slice() {
        b"1" => Ok(Some(Service::LegacyRust)),
        SHARED => Ok(Some(Service::Shared)),
        _ => Err(IO),
    }
}

fn open_keychain(
    dir: &Path,
    allowed: bool,
    read: impl FnOnce(Service) -> Result<Option<Vault>>,
) -> Result<Option<(Service, Vault)>> {
    let selected = marker_service(dir)?;
    let service = match selected {
        Some(_) if !allowed => return Err(IO),
        Some(s) => s,
        None if !allowed || dir.join("accounts").try_exists().map_err(|_| IO)? => return Ok(None),
        None => Service::Shared,
    };
    let Some(data) = read(service)? else {
        // A missing previously selected entry must never be treated as first run.
        if selected.is_some()
            || dir
                .parent()
                .ok_or(IO)?
                .join(".jauthx-keychain")
                .try_exists()
                .map_err(|_| IO)?
        {
            return Err("The selected Keychain record is missing. No data was replaced.");
        }
        // No credentials or preference are persisted until the first Save.
        return Ok(Some((service, Vault::default())));
    };
    if selected.is_none() {
        if dir.join("accounts").try_exists().map_err(|_| IO)? {
            return Err(CHANGED);
        }
        write_private(&dir.join("use-keychain"), SHARED, false)?;
    }
    Ok(Some((service, data)))
}
#[cfg(all(windows, feature = "nostartpin"))]
fn protect(data: &[u8], encrypt: bool) -> Result<Zeroizing<Vec<u8>>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
    use zeroize::Zeroize;
    let src = CRYPT_INTEGER_BLOB {
        cbData: data.len().try_into().map_err(|_| IO)?,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    // DPAPI uses this Windows user's credentials. Its buffer belongs to LocalFree.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &src,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &src,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 || out.pbData.is_null() {
            return Err(IO);
        }
        let b = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let result = Zeroizing::new(b.to_vec());
        b.zeroize();
        LocalFree(out.pbData.cast());
        Ok(result)
    }
}
impl Store {
    pub fn open(demo: bool) -> Result<(Self, Vault)> {
        let over = std::env::var_os("JAUTH_HOME");
        let profile = if cfg!(feature = "nostartpin") {
            "jauthx-rust"
        } else {
            "jauthx-public"
        };
        let dir = if demo {
            PathBuf::new()
        } else if let Some(path) = &over {
            if !std::path::Path::new(path).is_dir() {
                return Err(IO);
            }
            PathBuf::from(path).join(profile)
        } else {
            std::env::home_dir().ok_or(IO)?.join(format!(".{profile}"))
        };
        if !demo {
            let mut d = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                d.mode(0o700);
            }
            d.recursive(true).create(&dir).map_err(|_| IO)?;
            if dir.is_symlink() {
                return Err(IO);
            }
        }
        let this = Self {
            dir,
            keychain: None,
            demo,
            allow_keychain: !demo && over.is_none() && cfg!(target_os = "macos"),
            #[cfg(not(feature = "nostartpin"))]
            protected: Default::default(),
        };
        if !demo {
            return this.load(keychain::read);
        }
        let data = {
            let mut v = Vault {
                pin: new_pin("1234")?,
                rows: vec![],
            };
            for (i, s) in [
                "Studio", "Personal", "Work", "Mail", "Photos", "Cloud", "Projects",
            ]
            .iter()
            .enumerate()
            {
                v.rows.push(Account {
                    name: s.to_string(),
                    secret: data_encoding::BASE32_NOPAD.encode(&[i as u8 + 1; 20]),
                    prefix: if i % 2 == 0 {
                        "demo".into()
                    } else {
                        String::new()
                    },
                    suffix: if i % 3 == 0 {
                        "!".into()
                    } else {
                        String::new()
                    },
                })
            }
            v
        };
        Ok((this, data))
    }
    #[cfg(all(test, not(feature = "nostartpin")))]
    pub(crate) fn open_public(dir: PathBuf) -> Result<(Self, Vault)> {
        Self {
            dir,
            demo: false,
            keychain: None,
            allow_keychain: false,
            protected: Default::default(),
        }
        .load(|_| panic!("Unexpected keychain lookup"))
    }
    #[cfg(target_os = "macos")]
    pub fn can_use_keychain(&self) -> bool {
        self.allow_keychain
    }
    pub fn uses_keychain(&self) -> bool {
        self.keychain.is_some()
    }
    fn load(
        mut self,
        read: impl FnOnce(Service) -> Result<Option<Vault>>,
    ) -> Result<(Self, Vault)> {
        #[cfg(not(feature = "nostartpin"))]
        {
            self.protected = crate::protected::Protected::open(&self.dir)?;
        }
        #[cfg(all(feature = "nostartpin", target_os = "macos"))]
        if self.allow_keychain
            && self.dir.join("key").try_exists().map_err(|_| IO)?
            && self.dir.join("accounts").try_exists().map_err(|_| IO)?
        {
            // Also protect a dormant file vault when the active store is Keychain.
            self.key(false)?;
        }

        if let Some((service, data)) = open_keychain(&self.dir, self.allow_keychain, read)? {
            self.keychain = Some(service);
            #[cfg(not(feature = "nostartpin"))]
            self.protected.use_keychain();
            return Ok((self, data));
        }
        #[cfg(feature = "nostartpin")]
        let data = self.read_file()?.unwrap_or_default();
        #[cfg(not(feature = "nostartpin"))]
        let data = Vault::default();
        if !data.rows.is_empty() && data.pin.is_empty() {
            return Err(IO);
        }
        Ok((self, data))
    }
    #[cfg(all(feature = "nostartpin", not(windows)))]
    fn key(&self, create: bool) -> Result<Zeroizing<[u8; 32]>> {
        #[cfg(target_os = "macos")]
        if self.allow_keychain {
            return crate::file_key::file_key(&self.dir, create);
        }
        let _ = create;
        Err("Automatic file unlock requires the local macOS Keychain. Use the standard build for an isolated profile.")
    }
    #[cfg(feature = "nostartpin")]
    fn read_file(&self) -> Result<Option<Vault>> {
        let p = self.dir.join("accounts");
        if !p.try_exists().map_err(|_| IO)? {
            return Ok(None);
        }
        let b = read_limited(&p, LIMIT + 4096)?;
        #[cfg(windows)]
        let v = Vault::decode(&protect(&b, false)?)?;
        #[cfg(not(windows))]
        let v = unseal(&*self.key(false)?, &mut { b }, 16)?;
        Ok(Some(v))
    }

    pub fn save(&mut self, old: &Vault, new: &mut Vault, target: bool) -> Result<()> {
        self.save_with(old, new, target, keychain::read, keychain::write)
    }
    fn save_with(
        &mut self,
        old: &Vault,
        new: &mut Vault,
        target: bool,
        read: impl Fn(Service) -> Result<Option<Vault>>,
        write: impl FnOnce(Service, &Vault, bool) -> Result<()>,
    ) -> Result<()> {
        if self.demo {
            return Ok(());
        }
        #[cfg(not(feature = "nostartpin"))]
        if self.protected.locked() {
            return Err("Unlock the vault first.");
        }
        let marker = self.dir.join("use-keychain");
        let initial = self.uses_keychain() && old.rows.is_empty();
        if marker_service(&self.dir)? != self.keychain.filter(|_| !initial) {
            return Err(CHANGED);
        }
        if initial && self.dir.join("accounts").try_exists().map_err(|_| IO)? {
            return Err(CHANGED);
        }
        if target && !self.allow_keychain {
            return Err(IO);
        }
        if !target && (new.pin.is_empty() || (self.uses_keychain() && old.pin == new.pin)) {
            return Err("Create and confirm a new file PIN first.");
        }
        let active = if let Some(service) = self.keychain {
            let current = read(service)?;
            if current.as_ref() != (!initial).then_some(old) {
                return Err(CHANGED);
            }
            current
        } else {
            #[cfg(feature = "nostartpin")]
            if self.read_file()?.as_ref() != (!old.rows.is_empty()).then_some(old) {
                return Err(CHANGED);
            }
            #[cfg(not(feature = "nostartpin"))]
            if target {
                self.protected.check(&self.dir)?;
            }
            None
        };
        if target {
            let service = self.keychain.unwrap_or(Service::Shared);
            let existing = if self.uses_keychain() {
                active
            } else {
                read(service)?
            };
            if !self.uses_keychain() && existing.as_ref().is_some_and(|v| v.rows != new.rows) {
                return Err(
                    "Keychain contains different accounts. Export a backup before switching.",
                );
            }
            // Preserve a shared Java PIN if it exists, never copy a local verifier to Keychain.
            new.pin = existing.as_ref().map(|v| v.pin.clone()).unwrap_or_default();
            if existing.as_ref() != Some(new) {
                new.encode(false)?;
                write(service, new, existing.is_none())?;
                if read(service)?.as_ref() != Some(new) {
                    return Err("Keychain verification failed.");
                }
            }
            if !self.uses_keychain() || initial {
                write_private(&marker, SHARED, false)?;
            }
            self.keychain = Some(service);
            #[cfg(not(feature = "nostartpin"))]
            self.protected.use_keychain();
        } else {
            #[cfg(feature = "nostartpin")]
            self.save_automatic(old, new)?;
            #[cfg(not(feature = "nostartpin"))]
            self.protected.save(&self.dir, old, new)?;
            if self.uses_keychain() && !initial {
                fs::remove_file(marker).map_err(|_| IO)?;
            }
            self.keychain = None;
        }
        Ok(())
    }
    #[cfg(feature = "nostartpin")]
    fn save_automatic(&self, old: &Vault, new: &mut Vault) -> Result<()> {
        if self.uses_keychain() {
            new.prepare_file_pin()?;
        }
        let plain = new.encode(false)?;
        let path = self.dir.join("accounts");
        let replace = if self.uses_keychain() {
            self.read_file()?.is_some()
        } else {
            !old.rows.is_empty()
        };
        if self.uses_keychain() && replace {
            backup(&self.dir, &read_limited(&path, LIMIT + 4096)?)?;
        }
        #[cfg(windows)]
        let bytes = protect(&plain, true)?;
        #[cfg(not(windows))]
        let bytes = seal(&*self.key(true)?, &random::<16>()?, plain)?;
        write_private(&path, &bytes, replace)?;
        if self.read_file()?.as_ref() != Some(new) {
            return Err("File verification failed.");
        }
        Ok(())
    }
}
pub(super) fn backup(dir: &Path, encrypted: &[u8]) -> Result<()> {
    let backup = dir.join(format!(
        "accounts-{}.bak",
        data_encoding::HEXLOWER.encode(&random::<8>()?)
    ));
    write_private(&backup, encrypted, false)
}
impl Store {
    pub fn zoom(&self) -> u32 {
        if self.demo {
            return 150;
        }
        fs::read_to_string(self.dir.join("zoom"))
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(100)
            .clamp(100, 200)
    }
    pub fn set_zoom(&self, v: u32) {
        if !self.demo {
            let _ = write_private(&self.dir.join("zoom"), v.to_string().as_bytes(), true);
        }
    }
    #[cfg(windows)]
    pub fn position(&self) -> Option<(i32, i32)> {
        if self.demo {
            return None;
        }
        let path = self.dir.join("position");
        if !path.symlink_metadata().ok()?.is_file() {
            return None;
        }
        let bytes = read_limited(&path, 64).ok()?;
        let mut fields = std::str::from_utf8(&bytes).ok()?.split_ascii_whitespace();
        let point = (fields.next()?.parse().ok()?, fields.next()?.parse().ok()?);
        fields.next().is_none().then_some(point)
    }
    #[cfg(windows)]
    pub fn set_position(&self, (x, y): (i32, i32)) {
        if !self.demo {
            let _ = write_private(
                &self.dir.join("position"),
                format!("{x} {y}").as_bytes(),
                true,
            );
        }
    }
}
#[cfg(windows)]
#[test]
fn position_is_private_to_the_profile_and_ignored_in_demo() {
    let tmp = tempfile::tempdir().unwrap();
    let mut store = Store {
        dir: tmp.path().into(),
        demo: false,
        allow_keychain: false,
        keychain: None,
        #[cfg(not(feature = "nostartpin"))]
        protected: Default::default(),
    };
    let file = store.dir.join("position");
    assert_eq!(store.position(), None);
    store.set_position((120, 240));
    assert_eq!(store.position(), Some((120, 240)));
    store.set_position((-1920, -500));
    assert_eq!(store.position(), Some((-1920, -500)));
    store.demo = true;
    assert_eq!(store.position(), None);
    store.set_position((0, 0));
    store.demo = false;
    assert_eq!(store.position(), Some((-1920, -500)));
    for bad in ["", "10", "10 20 30", "foo 5", "12.5 13", "2147483648 3"] {
        fs::write(&file, bad).unwrap();
        assert_eq!(store.position(), None);
    }
    fs::write(&file, [0xff, b' ', b'2']).unwrap();
    assert_eq!(store.position(), None);
    fs::write(&file, format!("1 2{}", " ".repeat(64))).unwrap();
    assert_eq!(store.position(), None);
}
#[test]
fn java_keychain_selection() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join(".jauthx-rust");
    fs::create_dir(&dir).unwrap();
    let java = tmp.path().join(".jauthx-keychain");
    let own = dir.join("use-keychain");
    let no_query = |_| panic!("unexpected Keychain request");
    let (service, empty) = open_keychain(&dir, true, |_| Ok(None)).unwrap().unwrap();
    assert_eq!(service, Service::Shared);
    assert!(empty.rows.is_empty() && empty.pin.is_empty() && !own.exists());
    fs::write(&java, []).unwrap();
    assert!(open_keychain(&dir, false, no_query).unwrap().is_none());
    fs::write(dir.join("accounts"), []).unwrap();
    assert!(open_keychain(&dir, true, no_query).unwrap().is_none());
    fs::remove_file(dir.join("accounts")).unwrap();
    assert!(open_keychain(&dir, true, |_| Err(IO)).is_err());
    assert!(open_keychain(&dir, true, |_| Ok(None)).is_err());
    assert!(!own.exists());
    let (service, loaded) = open_keychain(&dir, true, |s| {
        assert_eq!(s, Service::Shared);
        Ok(Some(sample()))
    })
    .unwrap()
    .unwrap();
    assert_eq!(service, Service::Shared);
    assert!(loaded == sample());
    assert_eq!(marker_service(&dir).unwrap(), Some(Service::Shared));
    assert_eq!(fs::metadata(&java).unwrap().len(), 0);
    fs::write(&own, b"1").unwrap();
    assert_eq!(marker_service(&dir).unwrap(), Some(Service::LegacyRust));
    assert!(open_keychain(&dir, false, no_query).is_err());
    fs::write(&own, b"unrecognized").unwrap();
    assert!(open_keychain(&dir, true, no_query).is_err());
}

#[cfg(not(feature = "nostartpin"))]
#[test]
fn keychain_first_and_explicit_file_pin() {
    use std::cell::RefCell;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("test-profile");
    fs::create_dir(&dir).unwrap();
    let marker = dir.join("use-keychain");
    let record = RefCell::new(None::<Vault>);
    let read = |service| {
        assert_eq!(service, Service::Shared);
        Ok(record.borrow().clone())
    };
    let write = |service, value: &Vault, create| {
        assert_eq!(service, Service::Shared);
        assert_eq!(create, record.borrow().is_none());
        record.replace(Some(value.clone()));
        Ok(())
    };
    let load = || {
        Store {
            dir: dir.clone(),
            demo: false,
            allow_keychain: true,
            keychain: None,
            protected: Default::default(),
        }
        .load(read)
    };
    let (mut store, empty) = load().unwrap();
    assert!(store.uses_keychain() && empty.rows.is_empty() && !marker.exists());
    let mut v = sample();
    v.pin.clear();
    assert!(store.save_with(&empty, &mut v, false, read, write).is_err());
    assert!(!dir.join("accounts").exists());
    store.save_with(&empty, &mut v, true, read, write).unwrap();
    assert!(marker.exists() && record.borrow().as_ref() == Some(&v));
    let (mut store, old) = load().unwrap();
    assert!(store.uses_keychain() && !store.protected.locked() && old == v);
    let mut draft = old.clone();
    draft.pin = store.protected.stage("test passphrase").unwrap();
    store.protected.discard();
    assert!(store
        .save_with(&old, &mut draft, false, read, write)
        .is_err());
    assert!(marker.exists() && !dir.join("accounts").exists());
    draft.pin = store.protected.stage("test passphrase").unwrap();
    store
        .save_with(&old, &mut draft, false, read, write)
        .unwrap();
    assert!(!marker.exists() && dir.join("accounts").is_file());
    assert!(record.borrow().as_ref() == Some(&old));
    let (mut store, locked) = load().unwrap();
    assert!(locked.rows.is_empty() && store.protected.locked() && !store.uses_keychain());
    assert!(store
        .save_with(&locked, &mut draft, true, read, write)
        .is_err());
    let unlocked = store.protected.unlock(&dir, "test passphrase").unwrap();
    assert!(unlocked.rows == old.rows);
    let mut next = unlocked.clone();
    store
        .save_with(&unlocked, &mut next, true, read, write)
        .unwrap();
    assert!(store.uses_keychain() && !store.protected.locked() && next.pin.is_empty());
    let (mut store, active) = load().unwrap();
    assert!(store.uses_keychain() && !store.protected.locked());
    let mut new_file = active.clone();
    new_file.pin = store.protected.stage("another passphrase").unwrap();
    store
        .save_with(&active, &mut new_file, false, read, write)
        .unwrap();
    assert!(fs::read_dir(&dir).unwrap().any(|entry| entry
        .unwrap()
        .path()
        .extension()
        .is_some_and(|ext| ext == "bak")));
    let (mut store, _) = load().unwrap();
    assert!(store.protected.unlock(&dir, "test passphrase").is_err());
    assert!(
        store
            .protected
            .unlock(&dir, "another passphrase")
            .unwrap()
            .rows
            == old.rows
    );
}
#[cfg(all(feature = "nostartpin", windows))]
#[test]
fn synthetic_storage() {
    let tmp = tempfile::tempdir().unwrap();
    let mut store = Store {
        dir: tmp.path().into(),
        demo: false,
        allow_keychain: false,
        keychain: None,
    };
    let mut v = sample();
    store.save(&Vault::default(), &mut v, false).unwrap();
    assert!(store.read_file().unwrap().unwrap() == v);
    assert!(store.save(&Vault::default(), &mut v, false).is_err());
    let p = store.dir.join("accounts");
    let mut b = fs::read(&p).unwrap();
    assert!(!b.windows(8).any(|x| x == b"GEZDGNBV"));
    let i = b.len() / 2;
    b[i] ^= 1;
    fs::write(p, b).unwrap();
    assert!(store.read_file().is_err())
}
