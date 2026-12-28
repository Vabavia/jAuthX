use base64::{engine::general_purpose::STANDARD as B64, Engine};
use data_encoding::BASE32_NOPAD;
use ring::{
    aead, hmac, pbkdf2,
    rand::{SecureRandom, SystemRandom},
};
use std::{
    io::{Read, Write},
    num::NonZeroU32,
    path::Path,
};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};
pub type Result<T> = std::result::Result<T, &'static str>;
pub const LIMIT: usize = 8 * 1024 * 1024;
const INVALID: &str = "Invalid or damaged data.";
const PIN_PREFIX: &str = "$jAuthX$pbkdf2-sha256$600000$";
#[derive(Clone, Default, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct Account {
    pub name: String,
    pub secret: String,
    pub prefix: String,
    pub suffix: String,
}
#[derive(Clone, Default, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct Vault {
    pub pin: String,
    pub rows: Vec<Account>,
}
pub fn normalize(s: &str) -> Result<String> {
    let s = s.trim().replace(' ', "").to_ascii_uppercase();
    let v = s.trim_end_matches('=');
    if v.is_empty()
        || (s.len() != v.len() && (s.len() % 8 != 0 || s.len() - v.len() > 6))
        || BASE32_NOPAD.decode(v.as_bytes()).is_err()
    {
        return Err("Invalid Base32 secret.");
    }
    Ok(v.to_owned())
}
impl Account {
    pub fn code(&self, time: u64, next: bool) -> String {
        let Ok(bytes) = BASE32_NOPAD.decode(self.secret.as_bytes()) else {
            return String::new();
        };
        if bytes.is_empty() {
            return String::new();
        }
        let bytes = Zeroizing::new(bytes);
        let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, &bytes);
        let tag = hmac::sign(&key, &(time / 30 + u64::from(next)).to_be_bytes());
        let t = tag.as_ref();
        let i = (t[19] & 15) as usize;
        let value = u32::from_be_bytes(t[i..i + 4].try_into().unwrap()) & 0x7fffffff;
        format!("{:06}", value % 1_000_000)
    }
    pub fn copy(&self, time: u64, next: bool) -> String {
        format!("{}{}{}", self.prefix, self.code(time, next), self.suffix)
    }
}
pub fn random<const N: usize>() -> Result<[u8; N]> {
    let mut out = [0; N];
    SystemRandom::new()
        .fill(&mut out)
        .map_err(|_| "System random generator unavailable.")?;
    Ok(out)
}
fn iterations() -> NonZeroU32 {
    NonZeroU32::new(600000).unwrap()
}
pub(crate) fn derive(password: &str, salt: &[u8]) -> Zeroizing<[u8; 32]> {
    let mut out = Zeroizing::new([0; 32]);
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        iterations(),
        salt,
        password.as_bytes(),
        &mut *out,
    );
    out
}
pub fn new_pin(input: &str) -> Result<String> {
    if input.trim().is_empty() {
        return Err("Choose a non-empty PIN.");
    }
    let salt = random::<16>()?;
    Ok(format!(
        "{PIN_PREFIX}{}{}{}",
        B64.encode(salt),
        '$',
        B64.encode(&*derive(input, &salt))
    ))
}
pub fn matches(saved: &str, input: &str) -> bool {
    let Some((salt, key)) = saved
        .strip_prefix(PIN_PREFIX)
        .and_then(|s| s.split_once('$'))
    else {
        return false;
    };
    let (Ok(s), Ok(k)) = (B64.decode(salt), B64.decode(key)) else {
        return false;
    };
    s.len() == 16
        && k.len() == 32
        && pbkdf2::verify(
            pbkdf2::PBKDF2_HMAC_SHA256,
            iterations(),
            &s,
            input.as_bytes(),
            &k,
        )
        .is_ok()
}
// DataOutputStream.writeUTF uses Java modified UTF-8 with a big-endian byte length.
fn put(out: &mut Vec<u8>, s: &str) -> Result<()> {
    let b = cesu8::to_java_cesu8(s);
    let len = u16::try_from(b.len()).map_err(|_| "An account field is too long.")?;
    if out.len() + 2 + b.len() > LIMIT - 48 {
        return Err("Account list exceeds 8 MiB.");
    }
    out.extend(len.to_be_bytes());
    out.extend_from_slice(&b);
    Ok(())
}
fn get(src: &mut &[u8]) -> Result<String> {
    let mut n = [0; 2];
    src.read_exact(&mut n).map_err(|_| INVALID)?;
    let (bytes, left) = src
        .split_at_checked(u16::from_be_bytes(n) as usize)
        .ok_or(INVALID)?;
    *src = left;
    cesu8::from_java_cesu8(bytes)
        .map(|x| x.into_owned())
        .map_err(|_| INVALID)
}
impl Vault {
    // Only needed when leaving Keychain. Older Java records may contain the
    // original PIN. Never change the shared record just by opening it.
    #[cfg(any(feature = "nostartpin", test))]
    pub fn prepare_file_pin(&mut self) -> Result<()> {
        if let Some(encoded) = self.pin.strip_prefix(PIN_PREFIX) {
            if encoded.split_once('$').is_some_and(|(salt, check)| {
                B64.decode(salt).is_ok_and(|s| s.len() == 16)
                    && B64.decode(check).is_ok_and(|v| v.len() == 32)
            }) {
                return Ok(());
            }
        } else if !self.pin.starts_with("$jAuthX$") && !self.pin.trim().is_empty() {
            let verifier = new_pin(&self.pin)?;
            self.pin.zeroize();
            self.pin = verifier;
            return Ok(());
        }
        Err("Use Change PIN before switching to files.")
    }

    pub fn validate(&mut self) -> Result<()> {
        if !(1..=500).contains(&self.rows.len()) {
            return Err("Enter between 1 and 500 accounts.");
        }
        let mut names = std::collections::HashSet::new();
        for a in &mut self.rows {
            if a.name.trim().is_empty()
                || a.name.encode_utf16().count() > 256
                || a.name.chars().any(char::is_control)
                || !names.insert(&a.name)
            {
                return Err("Use unique names, 1–256 characters each.");
            }
            a.secret = normalize(&a.secret)?;
        }
        Ok(())
    }
    pub fn encode(&self, transfer: bool) -> Result<Zeroizing<Vec<u8>>> {
        let mut b = Zeroizing::new(Vec::new());
        put(&mut b, "jAuthX/1")?;
        put(&mut b, if transfer { "" } else { &self.pin })?;
        b.extend((self.rows.len() as u32).to_be_bytes());
        for a in &self.rows {
            for v in [&a.name, &a.secret, &a.prefix, &a.suffix] {
                put(&mut b, v)?
            }
        }
        Ok(b)
    }
    pub fn decode(mut b: &[u8]) -> Result<Self> {
        if get(&mut b)? != "jAuthX/1" {
            return Err(INVALID);
        }
        let pin = get(&mut b)?;
        let mut n = [0; 4];
        b.read_exact(&mut n).map_err(|_| INVALID)?;
        let count = u32::from_be_bytes(n);
        if !(1..=500).contains(&count) {
            return Err(INVALID);
        }
        let mut data = Self {
            pin,
            rows: Vec::new(),
        };
        for _ in 0..count {
            data.rows.push(Account {
                name: get(&mut b)?,
                secret: get(&mut b)?,
                prefix: get(&mut b)?,
                suffix: get(&mut b)?,
            })
        }
        if !b.is_empty() {
            return Err(INVALID);
        }
        data.validate()?;
        Ok(data)
    }
    pub fn export(&self, path: &Path, password: &str) -> Result<()> {
        if password.encode_utf16().count() < 12 {
            return Err("Use a transfer password of at least 12 characters.");
        }
        let mut header = random::<32>()?;
        header[..4].copy_from_slice(b"JAX\x01");
        let key = derive(password, &header[4..20]);
        let bytes = seal(&key, &header, self.encode(true)?)?;
        write_private(path, &bytes, false)
    }
    pub fn import(path: &Path, password: &str) -> Result<Self> {
        let mut b = read_limited(path, LIMIT)?;
        if b.len() < 48 || !b.starts_with(b"JAX\x01") {
            return Err("Expected a jAuthX transfer file.");
        }
        let key = derive(password, &b[4..20]);
        let mut v = unseal(&key, &mut b, 32)?;
        v.pin.zeroize();
        Ok(v)
    }
}

fn cipher(key: &[u8; 32]) -> Result<aead::LessSafeKey> {
    aead::UnboundKey::new(&aead::AES_256_GCM, key)
        .map(aead::LessSafeKey::new)
        .map_err(|_| INVALID)
}
pub fn seal(key: &[u8; 32], header: &[u8], mut text: Zeroizing<Vec<u8>>) -> Result<Vec<u8>> {
    let nonce = aead::Nonce::try_assume_unique_for_key(&header[header.len() - 12..])
        .map_err(|_| INVALID)?;
    cipher(key)?
        .seal_in_place_append_tag(nonce, aead::Aad::from(header), &mut *text)
        .map_err(|_| INVALID)?;
    let mut out = header.to_vec();
    out.extend_from_slice(&text);
    Ok(out)
}
pub fn unseal(key: &[u8; 32], data: &mut [u8], n: usize) -> Result<Vault> {
    Vault::decode(open_bytes(key, data, n)?)
}
pub(crate) fn open_bytes<'a>(key: &[u8; 32], data: &'a mut [u8], n: usize) -> Result<&'a [u8]> {
    if data.len() < n + 16 || n < 12 {
        return Err(INVALID);
    }
    let (header, body) = data.split_at_mut(n);
    let nonce = aead::Nonce::try_assume_unique_for_key(&header[n - 12..]).map_err(|_| INVALID)?;
    let plain = cipher(key)?
        .open_in_place(nonce, aead::Aad::from(&*header), body)
        .map_err(|_| "Incorrect password or damaged data.")?;
    Ok(plain)
}
pub fn read_limited(path: &Path, max: usize) -> Result<Zeroizing<Vec<u8>>> {
    let mut data = Zeroizing::new(Vec::new());
    let f = std::fs::File::open(path).map_err(|_| "Cannot open file.")?;
    if !f.metadata().map_err(|_| INVALID)?.is_file() {
        return Err(INVALID);
    }
    f.take(max as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| "Cannot read file.")?;
    if data.len() > max {
        return Err("File is too large.");
    }
    Ok(data)
}
pub fn write_private(path: &Path, b: &[u8], replace: bool) -> Result<()> {
    let mut f = tempfile::NamedTempFile::new_in(path.parent().ok_or(INVALID)?)
        .map_err(|_| "Cannot create private file.")?;
    f.write_all(b)
        .and_then(|_| f.as_file().sync_all())
        .map_err(|_| "Write failed.")?;
    if replace {
        f.persist(path)
    } else {
        f.persist_noclobber(path)
    }
    .map_err(|_| "Cannot save. Check permissions or choose a new file name.")?;
    Ok(())
}
#[cfg(test)]
pub fn sample() -> Vault {
    Vault {
        pin: "not-exported".into(),
        rows: vec![Account {
            name: "Тест 🗝".into(),
            // RFC 4226, Appendix D. Use the published ASCII test vector.
            secret: BASE32_NOPAD.encode(b"12345678901234567890"),
            prefix: "a\0+".into(),
            suffix: "\\\n*".into(),
        }],
    }
}
#[test]
fn java_file_pin_transition() {
    let mut v = sample();
    v.pin = "0001".into();
    v.prepare_file_pin().unwrap();
    assert!(matches(&v.pin, "0001"));
    let verifier = v.pin.clone();
    v.prepare_file_pin().unwrap();
    assert!(v.pin == verifier);
    v.pin = format!("{PIN_PREFIX}invalid");
    assert!(v.prepare_file_pin().is_err());
    v.pin.clear();
    assert!(v.prepare_file_pin().is_err());
}
#[test]
fn vectors() {
    let v = sample();
    let a = &v.rows[0];
    assert_eq!(a.code(59, false), "287082");
    assert_eq!(a.code(59, true), a.code(60, false));
    assert_eq!(a.copy(59, false), "a\0+287082\\\n*");
    assert!(Vault::decode(&v.encode(false).unwrap()).unwrap() == v);
    let pin = new_pin("0001").unwrap();
    assert!(matches(&pin, "0001"));
    assert!(!matches(&pin, "1"));
}
#[test]
#[ignore = "requires fixtures from tests/Interop.java"]
fn java_interop() {
    let dir = std::path::PathBuf::from(std::env::var_os("JAUTHX_FIXTURES").unwrap());
    let pass = "демо пароль 42";
    let v = Vault::import(&dir.join("java.jauthx"), pass).unwrap();
    assert!(v.rows == sample().rows && v.pin.is_empty());
    sample().export(&dir.join("rust.jauthx"), pass).unwrap();
    for i in 0..2 {
        let a = crate::qr::file(&dir.join(format!("qr{i}.png"))).unwrap();
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].name, "demo");
        assert!(a[0].secret == "JBSWY3DPEHPK3PXP");
    }
}
#[test]
fn transfer() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("demo.jauthx");
    let v = sample();
    let pass = "демо пароль 42";
    v.export(&p, pass).unwrap();
    assert!(v.export(&p, pass).is_err());
    assert!(Vault::import(&p, "wrong").is_err());
    let read = Vault::import(&p, pass).unwrap();
    assert!(read.pin.is_empty() && read.rows == v.rows);
    let mut b = std::fs::read(&p).unwrap();
    b[35] ^= 1;
    std::fs::write(&p, &b).unwrap();
    assert!(Vault::import(&p, pass).is_err());
}
