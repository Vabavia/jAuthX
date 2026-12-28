//! Modeless, DPI-aware Win32 editor. Only the editor owns the draft, so Cancel
//! can discard every change (including a staged PIN) without touching the vault.
#[path = "win_editor_io.rs"]
mod io;

use crate::{
    model::{self, Account, Result, Vault},
    qr, Shared,
};
use io::File;
use std::{
    cell::RefCell,
    path::PathBuf,
    ptr::{null, null_mut},
    rc::Rc,
};
use windows_sys::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{
            LibraryLoader::GetModuleHandleW,
            SystemServices::{SS_CENTER, SS_CENTERIMAGE, SS_ICON, SS_NOPREFIX, SS_REALSIZEIMAGE},
        },
        UI::{
            Controls::{
                SetScrollInfo, EM_EMPTYUNDOBUFFER, EM_SETLIMITTEXT, EM_SETMARGINS,
                EM_SETPASSWORDCHAR, EM_SETSEL,
            },
            HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow},
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
    },
};
use zeroize::Zeroizing;

const WINDOW: PCWSTR = w!("jAuthX.Editor");
const PANE: PCWSTR = w!("jAuthX.Editor.Pane");
const ADD: i32 = 10;
const EXPORT: i32 = 11;
const IMPORT: i32 = 12;
const PIN: i32 = 13;
const QR: i32 = 14;
const PASTE: i32 = 15;
const REVEAL: i32 = 16;
const REVEAL_AGAIN: i32 = 17;
const DEL: i32 = 18;
const NOTICE: i32 = 19;
const FIELD: i32 = 20;
const FIRST: i32 = 21;
const REPEAT: i32 = 22;
const ACTIONS: [(i32, &str, i32); 6] = [
    (ADD, "+", 34),
    (EXPORT, "Export…", 86),
    (IMPORT, "Import…", 86),
    (PIN, "Change PIN…", 128),
    (QR, "QR file…", 86),
    (PASTE, "Paste QR", 96),
];
const ROW: i32 = 32;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Login,
    Setup,
    Edit,
    Pin,
    Import,
    Export,
}

impl Page {
    fn repeated(self) -> bool {
        matches!(self, Self::Setup | Self::Pin | Self::Export)
    }
}

// A file picker or a focus change may dispatch nested messages synchronously.
// Each dispatch keeps the editor alive, even when the owner is closed inside it.
thread_local! {
    static ACTIVE: RefCell<Option<Rc<RefCell<Editor>>>>=const{RefCell::new(None)};
}

struct Editor {
    h: HWND,
    owner: HWND,
    shared: Shared,
    dpi: u32,
    fonts: Fonts,
    page: Page,
    staged_pin: Option<Zeroizing<String>>,
    file: Option<PathBuf>,
    form: Form,
    table: Option<Table>,
}

impl Drop for Editor {
    fn drop(&mut self) {
        // Escape, Cancel and closing the title bar all destroy the editor.
        // A successful Save has already consumed the pending PIN.
        if self.staged_pin.is_some() {
            self.shared.borrow_mut().discard_pin();
        }
    }
}

struct Form {
    panel: HWND,
    title: HWND,
    label: HWND,
    again: HWND,
    icon: HWND,
    first: HWND,
    repeat: HWND,
    reveal: HWND,
    reveal_again: HWND,
    ok: HWND,
    cancel: HWND,
    notice: HWND,
}

struct Table {
    panel: HWND,
    viewport: HWND,
    headers: [HWND; 4],
    rows: Vec<Row>,
    start: usize,
    visible: usize,
    wheel: i32,
    actions: [HWND; 6],
    save: HWND,
    cancel: HWND,
    notice: HWND,
}

struct Row {
    inputs: [HWND; 4],
    delete: HWND,
    onscreen: bool,
}

fn px(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

struct Fonts {
    ui: HFONT,
    mono: HFONT,
}
impl Fonts {
    unsafe fn new(dpi: u32) -> Self {
        let make = |face| {
            CreateFontW(
                -px(14, dpi),
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                face,
            )
        };
        Self {
            ui: make(w!("Segoe UI")),
            mono: make(w!("Consolas")),
        }
    }
    unsafe fn apply(&self, h: HWND) {
        let input = matches!(GetDlgCtrlID(h), FIELD | FIRST | REPEAT);
        let font = if input { self.mono } else { self.ui };
        SendMessageW(h, WM_SETFONT, font as usize, 1);
        if input {
            let m = px(4, GetDpiForWindow(h));
            SendMessageW(
                h,
                EM_SETMARGINS,
                (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
                (m | m << 16) as isize,
            );
        }
    }
    unsafe extern "system" fn update(h: HWND, data: LPARAM) -> i32 {
        (*(data as *const Self)).apply(h);
        1
    }
}
impl Drop for Fonts {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.ui);
            DeleteObject(self.mono);
        }
    }
}

fn wide(s: &str) -> Zeroizing<Vec<u16>> {
    Zeroizing::new(s.encode_utf16().chain([0]).collect())
}
unsafe fn set(h: HWND, value: &str) {
    SetWindowTextW(h, wide(value).as_ptr());
}
unsafe fn text(h: HWND) -> String {
    let len = GetWindowTextLengthW(h);
    let mut buf = Zeroizing::new(vec![0u16; len as usize + 1]);
    let n = GetWindowTextW(h, buf.as_mut_ptr(), len + 1);
    String::from_utf16_lossy(&buf[..n as usize])
}

unsafe fn widget(
    parent: HWND,
    class: PCWSTR,
    label: &str,
    id: i32,
    style: u32,
    ex: u32,
    fonts: &Fonts,
) -> Result<HWND> {
    let h = CreateWindowExW(
        ex,
        class,
        wide(label).as_ptr(),
        WS_CHILD | WS_VISIBLE | style,
        0,
        -500,
        1,
        1,
        parent,
        id as usize as HMENU,
        GetModuleHandleW(null()),
        null(),
    );
    if h.is_null() {
        return Err("Windows could not create the editor controls.");
    }
    fonts.apply(h);
    Ok(h)
}
unsafe fn panel(parent: HWND, scroll: bool, f: &Fonts) -> Result<HWND> {
    widget(
        parent,
        PANE,
        "",
        0,
        WS_CLIPCHILDREN | if scroll { WS_VSCROLL } else { 0 },
        WS_EX_CONTROLPARENT,
        f,
    )
}
unsafe fn button(parent: HWND, name: &str, id: i32, f: &Fonts) -> Result<HWND> {
    let flags = if id == IDOK {
        BS_DEFPUSHBUTTON
    } else {
        BS_PUSHBUTTON
    };
    widget(
        parent,
        w!("BUTTON"),
        name,
        id,
        WS_TABSTOP | (BS_NOTIFY | flags) as u32,
        0,
        f,
    )
}
unsafe fn label(parent: HWND, name: &str, f: &Fonts) -> Result<HWND> {
    widget(
        parent,
        w!("STATIC"),
        name,
        0,
        SS_NOPREFIX | SS_CENTERIMAGE,
        0,
        f,
    )
}
unsafe fn notice(parent: HWND, f: &Fonts) -> Result<HWND> {
    widget(
        parent,
        w!("STATIC"),
        "",
        NOTICE,
        SS_NOPREFIX | SS_CENTER,
        0,
        f,
    )
}
unsafe fn input(parent: HWND, value: &str, id: i32, f: &Fonts) -> Result<HWND> {
    let password = if id == FIELD { 0 } else { ES_PASSWORD };
    let h = widget(
        parent,
        w!("EDIT"),
        value,
        id,
        WS_TABSTOP | (ES_AUTOHSCROLL | password) as u32,
        WS_EX_CLIENTEDGE,
        f,
    )?;
    SendMessageW(h, EM_SETLIMITTEXT, 65535, 0);
    Ok(h)
}
unsafe fn show(h: HWND, yes: bool) {
    ShowWindow(h, if yes { SW_SHOWNOACTIVATE } else { SW_HIDE });
}
unsafe fn place(h: HWND, x: i32, y: i32, w: i32, height: i32) {
    SetWindowPos(
        h,
        null_mut(),
        x,
        y,
        w.max(1),
        height.max(1),
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
}
unsafe fn client(h: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    (r.right, r.bottom)
}

impl Row {
    unsafe fn new(parent: HWND, a: &Account, f: &Fonts) -> Result<Self> {
        let mut row = Self {
            inputs: [null_mut(); 4],
            delete: null_mut(),
            onscreen: false,
        };
        for (i, s) in [&a.name, &a.secret, &a.prefix, &a.suffix]
            .into_iter()
            .enumerate()
        {
            let display = (i >= 2).then(|| Zeroizing::new(crate::edit_text(s)));
            row.inputs[i] = input(parent, display.as_ref().map_or(s, |v| v.as_str()), FIELD, f)?;
        }
        row.delete = button(parent, "−", DEL, f)?;
        Ok(row)
    }
    unsafe fn read(&self) -> Account {
        let [name, secret, prefix, suffix] = self.inputs.map(|h| text(h));
        Account {
            name,
            secret,
            prefix: crate::raw_text(&prefix),
            suffix: crate::raw_text(&suffix),
        }
    }
}

impl Drop for Row {
    fn drop(&mut self) {
        // The controls may already have been destroyed with their parent.
        for h in self.inputs.into_iter().chain([self.delete]) {
            if !h.is_null() {
                unsafe {
                    DestroyWindow(h);
                }
            }
        }
    }
}

impl Form {
    unsafe fn new(owner: HWND, f: &Fonts) -> Result<Self> {
        let p = panel(owner, false, f)?;
        Ok(Self {
            panel: p,
            title: label(p, "", f)?,
            label: label(p, "", f)?,
            again: label(p, "Repeat", f)?,
            first: input(p, "", FIRST, f)?,
            reveal: button(p, "Show", REVEAL, f)?,
            repeat: input(p, "", REPEAT, f)?,
            reveal_again: button(p, "Show", REVEAL_AGAIN, f)?,
            ok: button(p, "OK", IDOK, f)?,
            cancel: button(p, "Cancel", IDCANCEL, f)?,
            icon: widget(p, w!("STATIC"), "", 0, SS_ICON | SS_REALSIZEIMAGE, 0, f)?,
            notice: notice(p, f)?,
        })
    }
    unsafe fn reset(&self, page: Page, public: bool) {
        let (title, label) = match page {
            Page::Login | Page::Edit => ("", ""),
            Page::Setup | Page::Pin if public => ("PIN or passphrase · 8+ characters", "New PIN"),
            Page::Setup => ("Set your editor PIN", "New PIN"),
            Page::Pin => ("Change PIN · applies on Save", "New PIN"),
            Page::Import => ("Import accounts", "Transfer password"),
            Page::Export => ("Export · 12 or more characters", "Transfer password"),
        };
        set(self.title, title);
        set(self.label, label);
        set(self.notice, "");
        for (h, b) in [(self.first, self.reveal), (self.repeat, self.reveal_again)] {
            set(h, "");
            SendMessageW(h, EM_EMPTYUNDOBUFFER, 0, 0);
            Self::mask(h, b, true);
        }
        for h in [self.title, self.label, self.cancel] {
            show(h, page != Page::Login);
        }
        for h in [self.repeat, self.again, self.reveal_again] {
            show(h, page.repeated());
        }
        show(self.icon, page == Page::Login);
        show(self.panel, page != Page::Edit);
    }
    unsafe fn mask(h: HWND, b: HWND, hide: bool) {
        SendMessageW(h, EM_SETPASSWORDCHAR, if hide { 0x25cf } else { 0 }, 0);
        set(b, if hide { "Show" } else { "Hide" });
        InvalidateRect(h, null(), 1);
    }
    unsafe fn toggle(&self, again: bool) {
        let (h, b) = if again {
            (self.repeat, self.reveal_again)
        } else {
            (self.first, self.reveal)
        };
        Self::mask(
            h,
            b,
            SendMessageW(
                h,
                windows_sys::Win32::UI::Controls::EM_GETPASSWORDCHAR,
                0,
                0,
            ) == 0,
        );
        SetFocus(h);
    }
    unsafe fn layout(&self, page: Page, w: i32, h: i32, dpi: u32) {
        place(self.panel, 0, 0, w, h);
        let p = |v| px(v, dpi);
        if page == Page::Login {
            let mark = p(38);
            let icon = LoadImageW(
                GetModuleHandleW(null()),
                1usize as PCWSTR,
                IMAGE_ICON,
                mark,
                mark,
                LR_SHARED,
            );
            SendMessageW(self.icon, STM_SETICON, icon as usize, 0);
            let x = w - p(12) - mark;
            place(self.icon, x, p(10), mark, mark);
            place(self.ok, x - p(54), p(16), p(46), p(27));
            place(self.reveal, x - p(114), p(16), p(54), p(27));
            place(self.first, p(12), p(17), x - p(132), p(25));
            place(self.notice, p(8), p(51), w - p(16), h - p(54));
            return;
        }
        let card = w.min(p(386));
        let x = (w - card) / 2 + p(12);
        let width = card - p(24);
        let y = (h - p(if page.repeated() { 188 } else { 150 })) / 2;
        place(self.title, x, y, width, p(24));
        for (i, (label, input, button)) in [
            (self.label, self.first, self.reveal),
            (self.again, self.repeat, self.reveal_again),
        ]
        .into_iter()
        .enumerate()
        {
            let row = y + p(34 + 36 * i as i32);
            place(label, x, row, p(120), p(26));
            place(input, x + p(125), row, width - p(185), p(25));
            place(button, x + width - p(54), row - p(1), p(54), p(27));
        }
        let below = y + p(if page.repeated() { 106 } else { 70 });
        place(self.notice, x, below, width, p(42));
        place(self.ok, w / 2 - p(84), below + p(48), p(80), p(28));
        place(self.cancel, w / 2 + p(4), below + p(48), p(80), p(28));
    }
}

impl Table {
    unsafe fn new(parent: HWND, f: &Fonts) -> Result<Self> {
        let pane = panel(parent, false, f)?;
        let mut headers = [null_mut(); 4];
        for (h, title) in headers
            .iter_mut()
            .zip(["Provider", "Secret", "Prefix", "Suffix"])
        {
            *h = label(pane, title, f)?;
        }
        let viewport = panel(pane, true, f)?;
        let mut actions = [null_mut(); 6];
        for (h, (id, title, _)) in actions.iter_mut().zip(ACTIONS) {
            *h = button(pane, title, id, f)?;
        }
        Ok(Self {
            panel: pane,
            viewport,
            headers,
            rows: vec![],
            start: 0,
            visible: 1,
            wheel: 0,
            actions,
            save: button(pane, "Save", IDOK, f)?,
            cancel: button(pane, "Cancel", IDCANCEL, f)?,
            notice: notice(pane, f)?,
        })
    }

    unsafe fn replace(&mut self, rows: &[Account], f: &Fonts) -> Result<()> {
        let staged = if rows.is_empty() {
            vec![Row::new(self.viewport, &Account::default(), f)?]
        } else {
            rows.iter()
                .map(|a| Row::new(self.viewport, a, f))
                .collect::<Result<Vec<_>>>()?
        };
        self.rows = staged;
        Ok(())
    }

    unsafe fn read(&self) -> Vec<Account> {
        self.rows
            .iter()
            .map(|r| r.read())
            .filter(|row| {
                !row.name.is_empty()
                    || !row.secret.is_empty()
                    || !row.prefix.is_empty()
                    || !row.suffix.is_empty()
            })
            .collect()
    }

    unsafe fn layout(&mut self, w: i32, h: i32, dpi: u32) {
        place(self.panel, 0, 0, w, h);
        let p = |v| px(v, dpi);
        let pad = p(12);
        let available = h - p(35 + 126);
        self.visible = (available / p(ROW)).max(1) as usize;
        place(self.viewport, pad, p(35), w - 2 * pad, available);
        self.arrange(dpi);
        place(self.notice, pad, h - p(120), w - 2 * pad, p(38));
        let total = ACTIONS.iter().map(|(_, _, width)| p(*width)).sum::<i32>() + 5 * p(7);
        let mut x = (w - total) / 2;
        for (button, (_, _, width)) in self.actions.iter().zip(ACTIONS) {
            place(*button, x, h - p(79), p(width), p(28));
            x += p(width) + p(7);
        }
        place(self.save, w / 2 - p(92), h - p(41), p(88), p(29));
        place(self.cancel, w / 2 + p(4), h - p(41), p(88), p(29));
    }

    unsafe fn arrange(&mut self, dpi: u32) {
        let p = |v| px(v, dpi);
        let count = self.rows.len();
        self.start = self.start.min(count.saturating_sub(self.visible));
        let info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
            nPage: self.visible as u32,
            nMax: count as i32 - 1,
            nPos: self.start as i32,
            ..Default::default()
        };
        SetScrollInfo(self.viewport, SB_VERT, &info, 1);
        let (width, _) = client(self.viewport);
        let gap = p(7);
        let col = (width - p(28) - 4 * gap) / 4;
        let left = |i: usize| i as i32 * (col + gap);
        for (i, h) in self.headers.iter().enumerate() {
            place(*h, p(12) + left(i), p(6), col, p(25));
        }
        for (i, row) in self.rows.iter_mut().enumerate() {
            let visible = (self.start..self.start + self.visible).contains(&i);
            if !visible && !row.onscreen {
                continue;
            }
            // Keep offscreen rows in the Tab order. The native viewport clips
            // their children; EN_SETFOCUS brings them back before typing.
            let y = if visible {
                (i - self.start) as i32 * p(ROW) + p(2)
            } else {
                -500
            };
            row.onscreen = visible;
            for (j, &field) in row.inputs.iter().enumerate() {
                place(field, left(j), y, col, p(25));
            }
            place(row.delete, left(4), y - p(1), p(28), p(27));
            EnableWindow(row.delete, (count > 1) as i32);
        }
        EnableWindow(self.actions[0], (count < 500) as i32);
    }

    unsafe fn reveal(&mut self, h: HWND, dpi: u32) {
        let Some(i) = self
            .rows
            .iter()
            .position(|r| r.inputs.contains(&h) || r.delete == h)
        else {
            return;
        };
        if i < self.start {
            self.start = i;
        } else if i >= self.start + self.visible {
            self.start = i + 1 - self.visible;
        } else {
            return;
        }
        self.arrange(dpi);
    }

    unsafe fn scroll(&mut self, m: u32, wp: WPARAM, dpi: u32) {
        let next = if m == WM_MOUSEWHEEL {
            self.wheel += ((wp >> 16) as i16) as i32;
            let steps = self.wheel / WHEEL_DELTA as i32;
            self.wheel %= WHEEL_DELTA as i32;
            self.start as i32 - 3 * steps
        } else {
            match wp as u16 as i32 {
                SB_TOP => 0,
                SB_BOTTOM => self.rows.len() as i32,
                SB_LINEUP => self.start as i32 - 1,
                SB_LINEDOWN => self.start as i32 + 1,
                SB_PAGEUP => self.start as i32 - self.visible as i32,
                SB_PAGEDOWN => self.start as i32 + self.visible as i32,
                SB_THUMBTRACK | SB_THUMBPOSITION => {
                    let mut info = SCROLLINFO {
                        cbSize: size_of::<SCROLLINFO>() as u32,
                        fMask: SIF_TRACKPOS,
                        ..Default::default()
                    };
                    GetScrollInfo(self.viewport, SB_VERT, &mut info);
                    info.nTrackPos
                }
                _ => return,
            }
        };
        self.start = next.max(0) as usize;
        self.arrange(dpi);
    }
}

unsafe fn outer(dpi: u32, width: i32, height: i32, style: u32) -> (i32, i32) {
    let mut r = RECT {
        right: px(width, dpi),
        bottom: px(height, dpi),
        ..Default::default()
    };
    AdjustWindowRectExForDpi(&mut r, style, 0, 0, dpi);
    (r.right - r.left, r.bottom - r.top)
}

impl Editor {
    unsafe fn center(&self) {
        let large = self.table.is_some();
        let style = WS_CLIPCHILDREN
            | if large {
                WS_OVERLAPPEDWINDOW
            } else {
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU
            };
        let (cw, ch) = if large {
            (840, 420)
        } else if self.page == Page::Login {
            (294, 92)
        } else {
            (386, 214)
        };
        let (mut w, mut h) = outer(self.dpi, cw, ch, style);
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(
            MonitorFromWindow(self.h, MONITOR_DEFAULTTONEAREST),
            &mut monitor,
        );
        let r = monitor.rcWork;
        w = w.min(r.right - r.left);
        h = h.min(r.bottom - r.top);
        let old = GetWindowLongW(self.h, GWL_STYLE) as u32;
        SetWindowLongW(self.h, GWL_STYLE, (style | (old & WS_VISIBLE)) as i32);
        SetWindowPos(
            self.h,
            null_mut(),
            (r.right + r.left - w) / 2,
            (r.bottom + r.top - h) / 2,
            w,
            h,
            SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }

    unsafe fn layout(&mut self) {
        let (w, h) = client(self.h);
        if self.page == Page::Edit {
            if let Some(t) = &mut self.table {
                t.layout(w, h, self.dpi);
            }
        } else {
            self.form.layout(self.page, w, h, self.dpi);
        }
    }

    unsafe fn show_page(&mut self, page: Page) {
        self.page = page;
        let public = !cfg!(feature = "nostartpin") && !self.shared.borrow().store.demo;
        self.form.reset(page, public);
        if let Some(table) = &self.table {
            show(table.panel, page == Page::Edit);
            set(table.notice, "");
        }
        self.layout();
        if page == Page::Edit {
            let t = self.table.as_ref().unwrap();
            SetFocus(t.rows[t.start].inputs[0]);
        } else {
            SetFocus(self.form.first);
        }
    }

    unsafe fn notice(&self, message: &str) {
        let h = if self.page == Page::Edit {
            self.table.as_ref().unwrap().notice
        } else {
            self.form.notice
        };
        set(h, message);
    }

    unsafe fn open_table(&mut self) -> Result<()> {
        let st = self.shared.borrow();
        let demo = st.store.demo;
        let mut table = Table::new(self.h, &self.fonts)?;
        if let Err(e) = table.replace(&st.vault.rows, &self.fonts) {
            DestroyWindow(table.panel);
            return Err(e);
        }
        let setup = self.page == Page::Setup;
        drop(st);
        self.table = Some(table);
        set(
            self.h,
            if demo {
                "Edit · Demo · changes are temporary"
            } else {
                "Edit"
            },
        );
        self.center();
        self.show_page(Page::Edit);
        if setup {
            self.notice("Add a key or import a .jauthx file, then Save.");
        }
        Ok(())
    }

    unsafe fn merge(&mut self, accounts: &[Account]) -> Result<()> {
        let table = self.table.as_mut().unwrap();
        let mut rows = table.read();
        let message = crate::merge(&mut rows, accounts)?;
        table.replace(&rows, &self.fonts)?;
        table.start = table.rows.len();
        self.show_page(Page::Edit);
        self.notice(&message);
        Ok(())
    }

    unsafe fn paste(&mut self, explicit: bool) -> Result<bool> {
        if let Some(accounts) = io::paste(self.h)? {
            self.merge(&accounts)?;
            Ok(true)
        } else if explicit {
            Err("Copy a screenshot or one image file first.")
        } else {
            Ok(false)
        }
    }

    unsafe fn pick(&mut self, mode: File) -> Result<()> {
        let Some(path) = io::pick(self.h, mode)? else {
            return Ok(());
        };
        if IsWindow(self.h) == 0 {
            return Ok(());
        }
        if mode == File::Qr {
            return self.merge(&qr::file(&path)?);
        }
        self.file = Some(path);
        self.show_page(if mode == File::Import {
            Page::Import
        } else {
            Page::Export
        });
        Ok(())
    }

    unsafe fn draft(&self) -> Result<Vault> {
        let mut v = Vault {
            pin: match &self.staged_pin {
                Some(pin) => pin.as_str().to_owned(),
                None => self.shared.borrow().vault.pin.clone(),
            },
            rows: self.table.as_ref().unwrap().read(),
        };
        v.validate()?;
        Ok(v)
    }

    unsafe fn confirm(&mut self) -> Result<()> {
        let first = Zeroizing::new(text(self.form.first));
        if self.page.repeated() && first != Zeroizing::new(text(self.form.repeat)) {
            return Err("The two values do not match.");
        }
        match self.page {
            Page::Login => {
                let locked = self.shared.borrow().locked();
                if locked {
                    let result = self.shared.borrow_mut().unlock(&first);
                    set(self.form.first, "");
                    result?;
                    DestroyWindow(self.h);
                } else if !model::matches(&self.shared.borrow().vault.pin, &first) {
                    set(self.form.first, "");
                    return Err("Incorrect PIN.");
                } else {
                    self.open_table()?;
                }
            }
            Page::Setup => {
                let pin = self.shared.borrow_mut().stage_pin(&first)?;
                self.staged_pin = Some(Zeroizing::new(pin));
                self.open_table()?;
            }
            Page::Pin => {
                let pin = self.shared.borrow_mut().stage_pin(&first)?;
                self.staged_pin = Some(Zeroizing::new(pin));
                let table = self.table.as_ref().unwrap();
                set(table.actions[3], "Change PIN… *");
                self.show_page(Page::Edit);
                self.notice("PIN changed. Save to apply.");
            }
            Page::Edit => {
                let draft = self.draft()?;
                self.shared.borrow_mut().save(draft, false)?;
                self.staged_pin = None;
                if !self.owner.is_null() {
                    PostMessageW(self.owner, WM_APP + 1, 0, 0);
                }
                DestroyWindow(self.h);
            }
            Page::Import => {
                let v = Vault::import(self.file.as_ref().ok_or("Choose a file.")?, &first)?;
                self.merge(&v.rows)?;
            }
            Page::Export => {
                self.draft()?
                    .export(self.file.as_ref().ok_or("Choose a file.")?, &first)?;
                self.show_page(Page::Edit);
                self.notice("Encrypted transfer file saved.");
            }
        }
        Ok(())
    }

    unsafe fn command(&mut self, id: i32, action: u32, source: HWND) -> Result<()> {
        if matches!(action, EN_SETFOCUS | BN_SETFOCUS) && self.page == Page::Edit {
            if let Some(t) = &mut self.table {
                t.reveal(source, self.dpi);
            }
            return Ok(());
        }
        if action != BN_CLICKED {
            return Ok(());
        }
        match id {
            IDOK => self.confirm()?,
            IDCANCEL => match self.page {
                Page::Edit | Page::Setup | Page::Login => {
                    DestroyWindow(self.h);
                }
                _ => self.show_page(Page::Edit),
            },
            REVEAL | REVEAL_AGAIN => self.form.toggle(id == REVEAL_AGAIN),
            _ if self.page != Page::Edit => (),
            ADD => {
                let t = self.table.as_mut().unwrap();
                if t.rows.len() >= 500 {
                    return Err("The account limit is 500.");
                }
                let row = Row::new(t.viewport, &Account::default(), &self.fonts)?;
                let input = row.inputs[0];
                t.rows.push(row);
                t.start = t.rows.len();
                t.arrange(self.dpi);
                SetFocus(input);
                set(t.notice, "");
            }
            DEL => {
                let t = self.table.as_mut().unwrap();
                if t.rows.len() > 1 {
                    if let Some(i) = t.rows.iter().position(|r| r.delete == source) {
                        t.rows.remove(i);
                        t.arrange(self.dpi);
                        SetFocus(t.rows[i.min(t.rows.len() - 1)].inputs[0]);
                        set(t.notice, "");
                    }
                }
            }
            PIN => self.show_page(Page::Pin),
            IMPORT => self.pick(File::Import)?,
            EXPORT => self.pick(File::Export)?,
            QR => self.pick(File::Qr)?,
            PASTE => {
                self.paste(true)?;
            }
            _ => (),
        }
        Ok(())
    }

    unsafe fn dispatch(&mut self, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        match m {
            WM_COMMAND => {
                if let Err(e) = self.command(w as u16 as i32, (w >> 16) as u32, l as HWND) {
                    self.notice(e);
                    if self.page != Page::Edit {
                        SetFocus(self.form.first);
                        SendMessageW(self.form.first, EM_SETSEL, 0, -1);
                    }
                }
            }
            WM_GETMINMAXINFO if self.table.is_some() => {
                let (x, y) = outer(self.dpi, 640, 270, WS_OVERLAPPEDWINDOW);
                (*(l as *mut MINMAXINFO)).ptMinTrackSize = POINT { x, y };
            }
            WM_SIZE if w as u32 != SIZE_MINIMIZED => self.layout(),
            WM_DPICHANGED => {
                self.dpi = w as u16 as u32;
                let fonts = Fonts::new(self.dpi);
                EnumChildWindows(
                    self.h,
                    Some(Fonts::update),
                    &fonts as *const Fonts as LPARAM,
                );
                self.fonts = fonts;
                let r = *(l as *const RECT);
                place(self.h, r.left, r.top, r.right - r.left, r.bottom - r.top);
                self.layout();
            }
            WM_VSCROLL | WM_MOUSEWHEEL if self.page == Page::Edit => {
                if let Some(t) = self.table.as_mut() {
                    t.scroll(m, w, self.dpi);
                }
            }
            WM_SETFOCUS => {
                let input = if self.page == Page::Edit {
                    let t = self.table.as_ref().unwrap();
                    t.rows[t.start].inputs[0]
                } else {
                    self.form.first
                };
                SetFocus(input);
            }
            _ => return None,
        }
        Some(0)
    }
}

unsafe extern "system" fn pane_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_COMMAND | WM_VSCROLL | WM_MOUSEWHEEL => SendMessageW(GetAncestor(h, GA_ROOT), m, w, l),
        WM_CTLCOLORSTATIC if GetDlgCtrlID(l as HWND) == NOTICE => {
            SetBkColor(w as HDC, GetSysColor(COLOR_BTNFACE));
            SetTextColor(w as HDC, 0x224097);
            GetSysColorBrush(COLOR_BTNFACE) as LRESULT
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}

unsafe extern "system" fn editor_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_NCDESTROY {
        ACTIVE.with(|active| active.borrow_mut().take());
        let owner = GetWindow(h, GW_OWNER);
        if !owner.is_null() {
            PostMessageW(owner, WM_APP + 2, 0, 0);
        } else {
            // Wake the startup loop even if a synchronous WM_CLOSE was
            // dispatched inside GetMessageW.
            PostMessageW(null_mut(), WM_NULL, 0, 0);
        }
    }
    if let Some(rc) = ACTIVE.with(|a| a.borrow().clone()) {
        if let Ok(mut editor) = rc.try_borrow_mut() {
            if let Some(out) = editor.dispatch(m, w, l) {
                return out;
            }
        }
    }
    DefWindowProcW(h, m, w, l)
}

unsafe fn init(h: HWND, owner: HWND, shared: Shared, setup: bool) -> Result<()> {
    let dpi = GetDpiForWindow(h);
    let fonts = Fonts::new(dpi);
    let form = Form::new(h, &fonts)?;
    let page = if setup { Page::Setup } else { Page::Login };
    let mut state = Editor {
        h,
        owner,
        shared,
        dpi,
        fonts,
        form,
        page,
        table: None,
        staged_pin: None,
        file: None,
    };
    state.center();
    state.show_page(page);
    let first = state.form.first;
    ACTIVE.with(|active| *active.borrow_mut() = Some(Rc::new(RefCell::new(state))));
    ShowWindow(h, SW_SHOWNORMAL);
    SetForegroundWindow(h);
    SetFocus(first);
    Ok(())
}

pub unsafe fn open(owner: HWND, shared: Shared) -> HWND {
    if let Some(rc) = ACTIVE.with(|a| a.borrow().clone()) {
        if let Ok(state) = rc.try_borrow() {
            let h = state.h;
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            SetForegroundWindow(h);
            return h;
        }
        return null_mut();
    }
    let module = GetModuleHandleW(null());
    for (class, proc) in [
        (
            WINDOW,
            editor_proc as unsafe extern "system" fn(_, _, _, _) -> _,
        ),
        (PANE, pane_proc),
    ] {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: module,
            hIcon: LoadIconW(module, 1usize as PCWSTR),
            hbrBackground: GetSysColorBrush(COLOR_BTNFACE),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassW(&wc);
    }
    let mut rect = RECT::default();
    GetWindowRect(owner, &mut rect);
    let setup = {
        let state = shared.borrow();
        !state.locked() && state.vault.rows.is_empty()
    };
    let title = if setup {
        w!("Set PIN")
    } else {
        w!("Enter PIN")
    };
    let h = CreateWindowExW(
        0,
        WINDOW,
        title,
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN,
        rect.left,
        rect.top,
        294,
        92,
        owner,
        null_mut(),
        module,
        null(),
    );
    if h.is_null() || init(h, owner, shared, setup).is_err() {
        if !h.is_null() {
            DestroyWindow(h);
        }
        MessageBoxW(
            owner,
            w!("Windows could not open the editor."),
            w!("jAuthX"),
            MB_ICONERROR,
        );
        return null_mut();
    }
    h
}

/// The startup window is the only top-level window until unlock or first Save.
/// Returning false closes the application without ever creating the display.
pub(super) unsafe fn startup(shared: &Shared) -> Result<bool> {
    let h = open(null_mut(), shared.clone());
    if h.is_null() {
        return Ok(false); // open already reported the creation error
    }
    let mut msg = MSG::default();
    while IsWindow(h) != 0 {
        let status = GetMessageW(&mut msg, null_mut(), 0, 0);
        if status <= 0 {
            DestroyWindow(h);
            return if status == 0 {
                Ok(false)
            } else {
                Err("Cannot process the startup window.")
            };
        }
        if !pretranslate(h, &msg) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    let state = shared.borrow();
    Ok(!state.locked() && !state.needs_setup() && !state.vault.rows.is_empty())
}

/// Called before TranslateMessage on the display thread.
pub unsafe fn pretranslate(editor: HWND, msg: &MSG) -> bool {
    if editor.is_null() || msg.hwnd.is_null() || GetAncestor(msg.hwnd, GA_ROOT) != editor {
        return false;
    }
    if msg.message == WM_KEYDOWN {
        let Some(rc) = ACTIVE.with(|a| a.borrow().clone()) else {
            return false;
        };
        let key = msg.wParam as u16;
        let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
        let id = GetDlgCtrlID(msg.hwnd);
        match key {
            VK_ESCAPE => {
                SendMessageW(editor, WM_COMMAND, IDCANCEL as usize, 0);
                return true;
            }
            VK_RETURN => {
                let Ok(state) = rc.try_borrow() else {
                    return false;
                };
                let repeat = state.form.repeat;
                let move_focus = id == FIRST && state.page.repeated();
                let save = state.page != Page::Edit;
                drop(state);
                if move_focus {
                    SetFocus(repeat);
                } else if matches!(
                    id,
                    IDOK | IDCANCEL
                        | ADD
                        | EXPORT
                        | IMPORT
                        | PIN
                        | QR
                        | PASTE
                        | REVEAL
                        | REVEAL_AGAIN
                        | DEL
                ) {
                    SendMessageW(msg.hwnd, BM_CLICK, 0, 0);
                } else if save {
                    SendMessageW(editor, WM_COMMAND, IDOK as usize, 0);
                }
                return true;
            }
            VK_A if ctrl && matches!(id, FIELD | FIRST | REPEAT) => {
                SendMessageW(msg.hwnd, EM_SETSEL, 0, -1);
                return true;
            }
            VK_V if ctrl => {
                let Ok(mut state) = rc.try_borrow_mut() else {
                    return false;
                };
                if state.page == Page::Edit {
                    return match state.paste(false) {
                        Ok(handled) => handled,
                        Err(e) => {
                            state.notice(e);
                            true
                        }
                    };
                }
            }
            _ => (),
        }
    }
    IsDialogMessageW(editor, msg) != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(feature = "nostartpin"))]
    #[test]
    #[ignore = "requires a Windows desktop; uses a temporary public profile"]
    fn public_startup() {
        unsafe {
            let tmp = tempfile::tempdir().unwrap();
            let profile = || Rc::new(RefCell::new(crate::State::open_test(tmp.path()).unwrap()));
            let active = || ACTIVE.with(|a| a.borrow().clone().unwrap());
            let command = |h, id| SendMessageW(h, WM_COMMAND, id as usize, 0);
            let repeat_pin = |h, value: &str| {
                set(active().borrow().form.first, value);
                set(active().borrow().form.repeat, value);
                command(h, IDOK);
            };
            let pin = "demo pin 1234";
            let shared = profile();
            assert!(shared.borrow().needs_setup());
            let h = open(null_mut(), shared.clone());
            repeat_pin(h, "1234");
            assert!(active().borrow().page == Page::Setup);
            repeat_pin(h, pin);
            assert!(active().borrow().page == Page::Edit);
            PostMessageW(h, WM_COMMAND, IDCANCEL as usize, 0);
            assert!(!startup(&shared).unwrap());
            assert!(profile().borrow().needs_setup());

            let h = open(null_mut(), shared.clone());
            repeat_pin(h, pin);
            command(h, IDOK); // An empty draft cannot complete setup.
            assert!(active().borrow().page == Page::Edit);
            let fields = active().borrow().table.as_ref().unwrap().rows[0].inputs;
            set(fields[0], "Test");
            set(fields[1], "JBSWY3DPEHPK3PXP");
            PostMessageW(h, WM_COMMAND, IDOK as usize, 0);
            PostMessageW(h, WM_CLOSE, 0, 0); // Do not hang if Save fails.
            assert!(startup(&shared).unwrap());
            assert_eq!(shared.borrow().vault.rows.len(), 1);
            let saved = shared.borrow().vault.rows.clone();

            let shared = profile();
            assert!(shared.borrow().locked());
            let h = open(null_mut(), shared.clone());
            assert!(active().borrow().page == Page::Login);
            set(active().borrow().form.first, "wrong passphrase");
            command(h, IDOK);
            assert!(shared.borrow().locked());
            assert!(shared.borrow().vault.rows.is_empty());
            assert!(active().borrow().table.is_none());
            PostMessageW(h, WM_CLOSE, 0, 0);
            assert!(!startup(&shared).unwrap());

            let h = open(null_mut(), shared.clone());
            set(active().borrow().form.first, pin);
            command(h, IDOK);
            assert_eq!(IsWindow(h), 0); // Unlock does not open Edit.
            assert!(!shared.borrow().locked());
            assert!(shared.borrow().vault.rows == saved);

            let h = open(null_mut(), shared.clone());
            set(active().borrow().form.first, pin);
            command(h, IDOK);
            assert!(active().borrow().page == Page::Edit);
            command(h, PIN);
            repeat_pin(h, "discarded pin");
            command(h, IDCANCEL);
            assert!(shared.borrow().vault.rows == saved);
            assert!(model::matches(&shared.borrow().vault.pin, pin));
        }
    }

    #[test]
    #[ignore = "requires a Windows desktop; opens a native editor with demo records"]
    fn editor_demo() {
        unsafe {
            let shared = Rc::new(RefCell::new(crate::State::open(true).unwrap()));
            let snapshot = shared.borrow().vault.clone();
            let active = || ACTIVE.with(|a| a.borrow().clone().unwrap());
            let command = |h, id| SendMessageW(h, WM_COMMAND, id as usize, 0);
            let enter = |h, input| {
                pretranslate(
                    h,
                    &MSG {
                        hwnd: input,
                        message: WM_KEYDOWN,
                        wParam: VK_RETURN as usize,
                        ..Default::default()
                    },
                )
            };

            let h = open(null_mut(), shared.clone());
            let first = active().borrow().form.first;
            set(first, "wrong");
            assert!(enter(h, first));
            assert!(active().borrow().page == Page::Login);
            assert!(text(first).is_empty());
            set(first, "1234");
            assert!(enter(h, first));
            assert!(active().borrow().page == Page::Edit);
            command(h, PIN);
            let repeat = active().borrow().form.repeat;
            set(first, "5678");
            assert!(enter(h, first));
            assert_eq!(GetFocus(), repeat);
            set(repeat, "5678");
            assert!(enter(h, repeat));
            assert!(active().borrow().page == Page::Edit);
            command(h, IDCANCEL);
            assert!(shared.borrow().vault == snapshot);
            assert_eq!(IsWindow(h), 0);

            shared.borrow_mut().vault.rows.clear();
            let h = open(null_mut(), shared.clone());
            let first = active().borrow().form.first;
            let repeat = active().borrow().form.repeat;
            set(first, "1357");
            set(repeat, "2468");
            command(h, IDOK);
            assert!(active().borrow().page == Page::Setup);
            set(repeat, "1357");
            command(h, IDOK);
            assert!(active().borrow().page == Page::Edit);
            let tmp = tempfile::tempdir().unwrap();
            let path = tmp.path().join("test.jauthx");
            let password = "test-transfer-password";
            model::sample().export(&path, password).unwrap();
            {
                let editor = active();
                let mut e = editor.borrow_mut();
                e.file = Some(path);
                e.show_page(Page::Import);
            }
            set(first, password);
            command(h, IDOK);
            assert!(active().borrow().draft().unwrap().rows == model::sample().rows);
            for _ in 0..12 {
                command(h, ADD);
            }
            SetWindowPos(h, null_mut(), 0, 0, 660, 315, SWP_NOMOVE | SWP_NOZORDER);
            assert!(active().borrow().table.as_ref().unwrap().start > 0);
            SendMessageW(h, WM_VSCROLL, SB_TOP as usize, 0);
            {
                let editor = active();
                let e = editor.borrow();
                let t = e.table.as_ref().unwrap();
                assert_eq!(t.start, 0);
                assert!(t.visible >= 2);
                let size = client(t.rows[0].inputs[0]);
                assert!(size.0 > 60 && size.1 > 12);
                for row in &t.rows[..2] {
                    for input in row.inputs {
                        assert_eq!(client(input), size);
                    }
                }
            }
            command(h, IDOK);
            assert_eq!(IsWindow(h), 0);
            assert!(shared.borrow().vault.rows == model::sample().rows);
            assert!(model::matches(&shared.borrow().vault.pin, "1357"));
        }
    }
}
