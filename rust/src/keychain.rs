use crate::model::*;
#[cfg(target_os = "macos")]
use std::ffi::c_void;
const FAIL: &str = "Cannot access macOS Keychain.";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    Shared,
    LegacyRust,
}
#[cfg(target_os = "macos")]
extern "C" {
    fn jx_read(
        legacy: i32,
        limit: usize,
        receive: unsafe extern "C" fn(*const u8, usize, *mut c_void),
        context: *mut c_void,
    ) -> i32;
    fn jx_write(legacy: i32, bytes: *const u8, len: usize, create: i32) -> i32;
}
#[cfg(any(target_os = "macos", test))]
fn readable(v: &Vault) -> zeroize::Zeroizing<String> {
    let mut s = zeroize::Zeroizing::new(String::from("jAuthX/3"));
    let esc = |s: &str| {
        s.replace('\\', "\\\\")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
            .replace('\0', "\\0")
    };
    for a in &v.rows {
        for (k, t) in [
            ("\n\nAccount: ", &a.name),
            ("\nSecret: ", &a.secret),
            ("\nPrefix: ", &a.prefix),
            ("\nSuffix: ", &a.suffix),
        ] {
            s.push_str(k);
            s.push_str(&esc(t));
        }
    }
    s.push_str("\n\nFile PIN: ");
    s.push_str(&esc(&v.pin));
    s
}
#[cfg(any(target_os = "macos", test))]
fn parse(s: &str) -> Result<Vault> {
    let lf;
    let s = if s.contains("\r\n") {
        lf = zeroize::Zeroizing::new(s.replace("\r\n", "\n"));
        lf.as_str()
    } else {
        s
    };
    let mut data = Vault::default();
    let field = |s: &str, k: &str| -> Result<String> {
        let mut v = String::new();
        if s.contains(['\n', '\r']) {
            return Err(FAIL);
        }
        let mut chars = s.strip_prefix(k).ok_or(FAIL)?.chars();
        while let Some(c) = chars.next() {
            v.push(if c == '\\' {
                match chars.next() {
                    Some('n') => '\n',
                    Some('r') => '\r',
                    Some('0') => '\0',
                    Some('\\') => '\\',
                    _ => return Err(FAIL),
                }
            } else {
                c
            })
        }
        Ok(v)
    };
    let (accounts, pin) = s.rsplit_once("\n\n").ok_or(FAIL)?;
    let mut blocks = accounts.split("\n\n");
    if blocks.next() != Some("jAuthX/3") {
        return Err(FAIL);
    }
    data.pin = field(pin, "File PIN: ")?;
    for block in blocks {
        let mut lines = block.split('\n');
        let mut value = |k| field(lines.next().ok_or(FAIL)?, k);
        data.rows.push(Account {
            name: value("Account: ")?,
            secret: value("Secret: ")?.replace('-', ""),
            prefix: value("Prefix: ")?,
            suffix: value("Suffix: ")?,
        });
        if lines.next().is_some() {
            return Err(FAIL);
        }
    }
    data.validate()?;
    Ok(data)
}
// jx_read calls this synchronously while its NSData is alive. Only the owned
// Vault survives the callback. No second copy of the plaintext is needed.
#[cfg(target_os = "macos")]
unsafe extern "C" fn receive_record(bytes: *const u8, len: usize, context: *mut c_void) {
    let output = unsafe { &mut *context.cast::<Result<Vault>>() };
    let data = unsafe { std::slice::from_raw_parts(bytes, len) };
    *output = std::str::from_utf8(data).map_err(|_| FAIL).and_then(parse);
}
pub fn read(_service: Service) -> Result<Option<Vault>> {
    #[cfg(target_os = "macos")]
    {
        let mut record: Result<Vault> = Err(FAIL);
        let legacy = (_service == Service::LegacyRust) as i32;
        let context = std::ptr::addr_of_mut!(record).cast();
        match unsafe { jx_read(legacy, 2 * LIMIT, receive_record, context) } {
            0 => return record.map(Some),
            1 => return Ok(None),
            _ => {}
        }
    }
    Err(FAIL)
}
pub fn write(_service: Service, _v: &Vault, _create: bool) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        let b = readable(_v);
        let legacy = (_service == Service::LegacyRust) as i32;
        if b.len() <= 2 * LIMIT
            && parse(&b)? == *_v
            && unsafe { jx_write(legacy, b.as_ptr(), b.len(), _create as i32) } == 0
        {
            return Ok(());
        }
    }
    Err(FAIL)
}
#[test]
fn readable_record() {
    let v = sample();
    let text = readable(&v);
    assert!(parse(&text).unwrap() == v);
    let java = text.replace('\n', "\r\n").replace("GEZD", "ge-zd ");
    assert!(parse(&java).unwrap() == v);
    assert!(parse(&format!("{}\nExtra", text.as_str())).is_err());
}

#[test]
#[ignore = "requires fixtures from tests/Interop.java"]
fn java_keychain_interop() {
    let dir = std::path::PathBuf::from(std::env::var_os("JAUTHX_FIXTURES").unwrap());
    let java = parse(&std::fs::read_to_string(dir.join("java-v3.txt")).unwrap()).unwrap();
    assert!(java.rows == sample().rows && matches(&java.pin, "1234"));
    let legacy = parse(&std::fs::read_to_string(dir.join("java-legacy.txt")).unwrap()).unwrap();
    assert!(legacy.rows == sample().rows && legacy.pin == "0001");
    let mut rust = sample();
    rust.pin = new_pin("1234").unwrap();
    write_private(&dir.join("rust-v3.txt"), readable(&rust).as_bytes(), false).unwrap();
}
