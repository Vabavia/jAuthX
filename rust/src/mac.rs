//! Main-thread bridge. AppKit receives only a borrowed UTF-8 value per call.
//! No borrow of State survives a callback or a nested run loop.
use super::*;
use std::{
    cell::RefCell,
    ffi::{c_char, CStr, CString},
    path::Path,
    ptr::null,
};
use zeroize::{Zeroize, Zeroizing};
type Text = *const c_char;
struct Session {
    state: State,
    draft: Option<Vault>,
    notice: String,
}
thread_local! {
    static SESSION:RefCell<Option<Session>>=const { RefCell::new(None) };
    static STRING:RefCell<Zeroizing<Vec<u8>>>=RefCell::new(Zeroizing::new(Vec::new()));
}
fn with<T>(f: impl FnOnce(&mut Session) -> T) -> T {
    SESSION.with(|s| f(s.borrow_mut().as_mut().expect("UI before store open")))
}
fn text(s: &str) -> Text {
    STRING.with(|b| {
        let mut b = b.borrow_mut();
        b.zeroize();
        b.extend_from_slice(s.as_bytes());
        b.push(0);
        b.as_ptr().cast()
    })
}
fn result(r: Result<()>) -> Text {
    match r {
        Ok(()) => null(),
        Err(e) => text(e),
    }
}
// Only the synchronous calls declared in mac.h supply these pointers.
unsafe fn input<'a>(p: Text) -> &'a str {
    if p.is_null() {
        ""
    } else {
        CStr::from_ptr(p).to_str().expect("AppKit UTF-8")
    }
}
extern "C" {
    fn jx_run(error: Text, expanded: i32);
}
pub fn run(state: Result<State>, expanded: bool) {
    let error = match state {
        Ok(state) => {
            SESSION.with(|s| {
                s.replace(Some(Session {
                    state,
                    draft: None,
                    notice: String::new(),
                }))
            });
            None
        }
        Err(e) => Some(CString::new(e).unwrap()),
    };
    unsafe {
        jx_run(
            error.as_ref().map_or(null(), |e| e.as_ptr()),
            expanded as i32,
        )
    };
    SESSION.with(|s| s.take());
    STRING.with(|s| s.borrow_mut().zeroize());
}
#[no_mangle]
unsafe extern "C" fn jx_asset(kind: i32, n: *mut usize) -> *const u8 {
    let b: &[u8] = match kind {
        0 => include_bytes!("../../JAuth/logo/lcd3.png"),
        1 => include_bytes!("../../JAuth/fonts/digital.ttf"),
        2 => include_bytes!("../../JAuth/logo/logo48.png"),
        _ => &[],
    };
    *n = b.len();
    b.as_ptr()
}
#[no_mangle]
extern "C" fn jx_demo() -> i32 {
    with(|s| s.state.store.demo as i32)
}
#[no_mangle]
extern "C" fn jx_public_profile() -> i32 {
    with(|s| (cfg!(not(feature = "nostartpin")) && !s.state.store.demo) as i32)
}
#[no_mangle]
extern "C" fn jx_locked() -> i32 {
    with(|s| s.state.locked() as i32)
}
#[no_mangle]
extern "C" fn jx_needs_setup() -> i32 {
    with(|s| s.state.needs_setup() as i32)
}
#[no_mangle]
unsafe extern "C" fn jx_unlock(pin: Text) -> Text {
    result(with(|s| s.state.unlock(input(pin))))
}
#[no_mangle]
extern "C" fn jx_allow_keychain() -> i32 {
    with(|s| s.state.store.can_use_keychain() as i32)
}
#[no_mangle]
extern "C" fn jx_keychain() -> i32 {
    with(|s| s.state.store.uses_keychain() as i32)
}
#[no_mangle]
extern "C" fn jx_zoom() -> i32 {
    with(|s| s.state.store.zoom() as i32)
}
#[no_mangle]
extern "C" fn jx_set_zoom(z: i32) {
    with(|s| s.state.store.set_zoom(z.clamp(100, 200) as u32))
}
#[no_mangle]
extern "C" fn jx_count() -> i32 {
    with(|s| s.state.vault.rows.len() as i32)
}
#[no_mangle]
extern "C" fn jx_name(i: i32) -> Text {
    with(|s| text(s.state.vault.rows.get(i as usize).map_or("", |a| &a.name)))
}
#[no_mangle]
extern "C" fn jx_mark(i: i32, c: i32) -> i32 {
    with(|s| {
        s.state.vault.rows.get(i as usize).is_some_and(|a| match c {
            2 => !a.prefix.is_empty(),
            3 => !a.suffix.is_empty(),
            _ => false,
        }) as i32
    })
}
#[no_mangle]
extern "C" fn jx_code(i: i32, next: i32, full: i32) -> Text {
    with(|s| {
        let Some(a) = s.state.vault.rows.get(i as usize) else {
            return text("");
        };
        let t = millis() / 1000;
        text(&Zeroizing::new(if full != 0 {
            a.copy(t, next != 0)
        } else {
            a.code(t, next != 0)
        }))
    })
}
#[no_mangle]
unsafe extern "C" fn jx_begin(pin: Text) -> Text {
    with(|s| {
        result((|| {
            if s.state.locked() {
                return Err("Unlock the profile first.");
            }
            s.cancel();
            let mut v = s.state.vault.clone();
            if !s.state.store.uses_keychain() {
                if v.rows.is_empty() {
                    v.pin = s.state.stage_pin(input(pin))?;
                } else if !model::matches(&v.pin, input(pin)) {
                    return Err("Incorrect PIN.");
                }
            }
            s.draft = Some(v);
            s.notice.clear();
            Ok(())
        })())
    })
}
#[no_mangle]
extern "C" fn jx_cancel() {
    with(Session::cancel);
    STRING.with(|b| b.borrow_mut().zeroize());
}
#[no_mangle]
extern "C" fn jx_rows() -> i32 {
    with(|s| s.draft.as_ref().map_or(0, |d| d.rows.len() as i32))
}
#[no_mangle]
extern "C" fn jx_field(i: i32, c: i32) -> Text {
    with(|s| {
        let Some(a) = s.draft.as_ref().and_then(|d| d.rows.get(i as usize)) else {
            return text("");
        };
        match c {
            0 => text(&a.name),
            1 => text(&a.secret),
            2 => text(&edit_text(&a.prefix)),
            3 => text(&edit_text(&a.suffix)),
            _ => text(""),
        }
    })
}
#[no_mangle]
extern "C" fn jx_clear() {
    with(|s| {
        if let Some(d) = &mut s.draft {
            d.rows.clear()
        }
    })
}
#[no_mangle]
unsafe extern "C" fn jx_add(n: Text, k: Text, p: Text, x: Text) {
    with(|s| {
        if let Some(d) = &mut s.draft {
            let a = Account {
                name: input(n).into(),
                secret: input(k).into(),
                prefix: raw_text(input(p)),
                suffix: raw_text(input(x)),
            };
            if !blank(&a) {
                d.rows.push(a)
            }
        }
    })
}
impl Session {
    fn cancel(&mut self) {
        if self.draft.take().is_some() {
            self.state.discard_pin();
        }
    }
    fn draft(&mut self) -> Result<&mut Vault> {
        self.draft.as_mut().ok_or("Open Edit first.")
    }
    fn merge(&mut self, rows: &[Account]) -> Result<()> {
        self.notice = merge(&mut self.draft()?.rows, rows)?;
        Ok(())
    }
}
#[no_mangle]
unsafe extern "C" fn jx_pin(p: Text) -> Text {
    result(with(|s| {
        let draft = s.draft.as_mut().ok_or("Open Edit first.")?;
        let pin = s.state.stage_pin(input(p))?;
        draft.pin.zeroize();
        draft.pin = pin;
        Ok(())
    }))
}
#[no_mangle]
extern "C" fn jx_discard_pin() {
    with(|s| {
        // Only undo a proposed move out of Keychain. An existing file draft
        // retains its PIN edits until the final Save or Cancel.
        if s.state.store.uses_keychain() {
            s.state.discard_pin();
            if let Some(draft) = &mut s.draft {
                draft.pin.zeroize();
                draft.pin.clone_from(&s.state.vault.pin);
            }
        }
    })
}
#[no_mangle]
extern "C" fn jx_save(target: i32) -> Text {
    result(with(|s| {
        let v = s.draft()?.clone();
        s.state.save(v, target != 0)?;
        s.draft = None;
        Ok(())
    }))
}
#[no_mangle]
unsafe extern "C" fn jx_transfer(export: i32, path: Text, p: Text) -> Text {
    result(with(|s| {
        let path = Path::new(input(path));
        if export != 0 {
            let mut v = s.draft()?.clone();
            v.validate()?;
            v.export(path, input(p))?;
            s.notice = "Encrypted transfer file saved.".into();
            Ok(())
        } else {
            s.merge(&Vault::import(path, input(p))?.rows)
        }
    }))
}
#[no_mangle]
unsafe extern "C" fn jx_qr(path: Text, bytes: *const u8, len: usize) -> Text {
    result(with(|s| {
        let rows = if !path.is_null() {
            qr::file(Path::new(input(path)))?
        } else if !bytes.is_null() && len <= 48 * 1024 * 1024 {
            qr::scan(std::slice::from_raw_parts(bytes, len))?
        } else {
            return Err("Copy a screenshot or one image file first.");
        };
        s.merge(&rows)
    }))
}
#[no_mangle]
extern "C" fn jx_notice() -> Text {
    with(|s| text(&s.notice))
}
