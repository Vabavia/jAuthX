#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[cfg(all(feature = "nostartpin", any(target_os = "macos", test)))]
mod file_key;
mod keychain;
#[cfg(target_os = "macos")]
mod mac;
mod model;
#[cfg(not(feature = "nostartpin"))]
mod protected;
mod qr;
mod store;
#[cfg(windows)]
mod win;
#[cfg(windows)]
mod win_editor;
use model::{Account, Result, Vault};
use std::{
    collections::HashSet,
    time::{SystemTime, UNIX_EPOCH},
};
use store::Store;

#[cfg(windows)]
type Shared = std::rc::Rc<std::cell::RefCell<State>>;

struct State {
    store: Store,
    vault: Vault,
    #[cfg(windows)]
    selected: usize,
    #[cfg(windows)]
    revision: u64,
}
impl State {
    fn open(demo: bool) -> Result<Self> {
        let (store, vault) = Store::open(demo)?;
        Ok(Self::from_store(store, vault))
    }
    #[cfg(all(test, not(feature = "nostartpin")))]
    fn open_test(dir: &std::path::Path) -> Result<Self> {
        let (store, vault) = Store::open_public(dir.to_owned())?;
        Ok(Self::from_store(store, vault))
    }
    fn from_store(store: Store, vault: Vault) -> Self {
        Self {
            store,
            vault,
            #[cfg(windows)]
            selected: 0,
            #[cfg(windows)]
            revision: 0,
        }
    }
    fn locked(&self) -> bool {
        #[cfg(not(feature = "nostartpin"))]
        return self.store.protected.locked();
        #[cfg(feature = "nostartpin")]
        false
    }
    fn needs_setup(&self) -> bool {
        (!cfg!(feature = "nostartpin") || self.store.uses_keychain())
            && !self.store.demo
            && !self.locked()
            && self.vault.rows.is_empty()
    }
    fn unlock(&mut self, pin: &str) -> Result<()> {
        #[cfg(not(feature = "nostartpin"))]
        if self.locked() {
            self.vault = self.store.protected.unlock(&self.store.dir, pin)?;
            return Ok(());
        }
        let _ = pin;
        Err("No locked profile.")
    }
    fn stage_pin(&mut self, input: &str) -> Result<String> {
        #[cfg(not(feature = "nostartpin"))]
        if !self.store.demo {
            return self.store.protected.stage(input);
        }
        model::new_pin(input)
    }
    fn discard_pin(&mut self) {
        #[cfg(not(feature = "nostartpin"))]
        self.store.protected.discard();
    }
    fn save(&mut self, mut v: Vault, target: bool) -> Result<()> {
        v.rows.retain(|r| !blank(r));
        v.validate()?;
        self.store.save(&self.vault, &mut v, target)?;
        #[cfg(windows)]
        {
            self.selected = self
                .vault
                .rows
                .get(self.selected)
                .and_then(|a| v.rows.iter().position(|x| x.name == a.name))
                .unwrap_or(0);
            self.revision += 1;
        }
        self.vault = v;
        Ok(())
    }
}
// Native edit controls use NUL-terminated text. Keep unusual Java fields reversible.
const ESC: &str = "[escaped] ";
fn edit_text(s: &str) -> String {
    if s.contains('\0') || s.contains(['\r', '\n']) || s.starts_with(ESC) {
        format!(
            "{ESC}{}",
            s.replace('\\', "\\\\")
                .replace('\0', "\\0")
                .replace('\r', "\\r")
                .replace('\n', "\\n")
        )
    } else {
        s.to_owned()
    }
}
fn raw_text(s: &str) -> String {
    let Some(rest) = s.strip_prefix(ESC) else {
        return s.to_owned();
    };
    let mut it = rest.chars();
    let mut out = String::new();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match it.next() {
            Some('0') => '\0',
            Some('r') => '\r',
            Some('n') => '\n',
            Some('\\') => '\\',
            _ => return s.to_owned(),
        });
    }
    out
}
#[test]
fn native_edit_roundtrip() {
    for v in ["", "a\0+", "a\\0", "あ\nб", "[escaped] hi\\0", "x\r"] {
        assert_eq!(raw_text(&edit_text(v)), v)
    }
}
fn blank(a: &Account) -> bool {
    [&a.name, &a.secret, &a.prefix, &a.suffix]
        .iter()
        .all(|v| v.is_empty())
}
fn merge(rows: &mut Vec<Account>, incoming: &[Account]) -> Result<String> {
    let mut names: HashSet<&str> = rows.iter().map(|a| a.name.as_str()).collect();
    let additions: Vec<_> = incoming
        .iter()
        .filter(|a| names.insert(&a.name))
        .cloned()
        .collect();
    let n = additions.len();
    if rows.iter().filter(|a| !blank(a)).count() + n > 500 {
        return Err("The account limit is 500.");
    }
    rows.retain(|a| !blank(a));
    rows.extend(additions);
    Ok(format!(
        "Added {n} · Skipped {} duplicates · Review and Save",
        incoming.len() - n
    ))
}
fn millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn main() {
    let demo = std::env::args().any(|a| a == "--demo");
    let expanded = std::env::args().any(|a| a == "--expanded");
    let state = State::open(demo);
    #[cfg(windows)]
    win::run(state, expanded);
    #[cfg(target_os = "macos")]
    mac::run(state, expanded);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn merge_into_draft() {
        let mut rows = vec![Account::default()];
        let a = model::sample().rows[0].clone();
        assert!(merge(&mut rows, &[a.clone(), a.clone()])
            .unwrap()
            .contains("Added 1"));
        assert!(rows == [a.clone()]);
        let mut full = vec![a; 500];
        let mut b = Account::default();
        b.name = "Extra".into();
        assert!(merge(&mut full, &[b]).is_err());
        assert_eq!(full.len(), 500);
    }
    #[test]
    fn rejected_save_keeps_original() {
        let mut s = State::open(true).unwrap();
        let old = s.vault.clone();
        let mut draft = old.clone();
        draft.rows[0].secret.clear();
        assert!(s.save(draft, false).is_err());
        assert!(s.vault == old);
        let mut next = old.clone();
        next.rows[0].name = "Edited".to_string();
        s.save(next, false).unwrap();
        assert_eq!(s.vault.rows[0].name, "Edited");
    }
}
