//! Windows field benchmark. No credential store, global input, clipboard or GPUI.
//! --native / --custom, optionally --pin. WM_APP+20 starts editing, +21
//! stops it, +22 reads the completed change count. Closing exits the process.
//! --custom --cell repaints the same text rectangle as a native EDIT.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("This benchmark requires Win32.");
}
#[cfg(windows)]
fn main() {
    unsafe { bench::run() }
}

#[cfg(windows)]
mod bench {
    use std::{
        cell::{Cell, RefCell},
        ptr::{null, null_mut},
    };
    use windows_sys::{
        core::w,
        Win32::{
            Foundation::*,
            Graphics::Gdi::*,
            System::LibraryLoader::GetModuleHandleW,
            UI::{
                Controls::{EM_REPLACESEL, EM_SETMARGINS, EM_SETPASSWORDCHAR, EM_SETSEL},
                HiDpi::*,
                Shell::{DefSubclassProc, SetWindowSubclass},
                WindowsAndMessaging::*,
            },
        },
    };

    const START: u32 = WM_APP + 20;
    const STOP: u32 = WM_APP + 21;
    const COUNT: u32 = WM_APP + 22;
    const MASK: u16 = 0x25cf;
    const TYPE: &[u8] = b"12345678";

    fn bounds(i: usize) -> RECT {
        let x = 8 + (i % 4) as i32 * 168;
        let y = 8 + (i / 4) as i32 * 32;
        RECT {
            left: x,
            top: y,
            right: x + 160,
            bottom: y + 25,
        }
    }
    struct App {
        native: bool,
        cell: bool,
        pin: bool,
        font: HFONT,
        fields: Vec<RefCell<Vec<u16>>>,
        first: Cell<HWND>,
        active: Cell<bool>,
        edits: Cell<usize>,
    }
    impl App {
        fn value(&self, i: usize) -> Vec<u16> {
            let value = self.fields[i].borrow();
            if self.pin {
                vec![MASK; value.len()]
            } else {
                value.clone()
            }
        }
        unsafe fn cursor(&self, dc: HDC, x: i32, y: i32, value: &[u16]) {
            let mut size = SIZE::default();
            GetTextExtentPoint32W(dc, value.as_ptr(), value.len() as i32, &mut size);
            let left = x + size.cx;
            FillRect(
                dc,
                &RECT {
                    left,
                    top: y,
                    right: left + 1,
                    bottom: y + size.cy,
                },
                GetSysColorBrush(COLOR_WINDOWTEXT),
            );
        }
        unsafe fn paint(&self, dc: HDC, area: RECT) {
            let prev = SelectObject(dc, self.font);
            FillRect(dc, &area, GetSysColorBrush(COLOR_BTNFACE));
            SetBkColor(dc, GetSysColor(COLOR_WINDOW));
            SetTextColor(dc, GetSysColor(COLOR_WINDOWTEXT));
            for i in 0..self.fields.len() {
                let b = bounds(i);
                if IntersectRect(&mut RECT::default(), &area, &b) == 0 {
                    continue;
                }
                FillRect(dc, &b, GetSysColorBrush(COLOR_WINDOW));
                FrameRect(dc, &b, GetSysColorBrush(COLOR_BTNSHADOW));
                if !self.native {
                    let v = self.value(i);
                    TextOutW(dc, b.left + 4, b.top + 4, v.as_ptr(), v.len() as i32);
                    if i == 0 {
                        self.cursor(dc, b.left + 4, b.top + 4, &v);
                    }
                }
            }
            SelectObject(dc, prev);
        }
        unsafe fn controls(&self, h: HWND) {
            for (i, field) in self.fields.iter().enumerate() {
                let b = bounds(i);
                let mut v = field.borrow().clone();
                v.push(0);
                let flags = ES_AUTOHSCROLL | if self.pin { ES_PASSWORD } else { 0 };
                let edit = CreateWindowExW(
                    0,
                    w!("EDIT"),
                    v.as_ptr(),
                    WS_CHILD | WS_VISIBLE | flags as u32,
                    b.left + 4,
                    b.top + 4,
                    152,
                    17,
                    h,
                    (i + 1) as HMENU,
                    GetModuleHandleW(null()),
                    null(),
                );
                assert!(!edit.is_null());
                SendMessageW(edit, WM_SETFONT, self.font as usize, 0);
                SendMessageW(
                    edit,
                    EM_SETMARGINS,
                    (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
                    0,
                );
                if self.pin {
                    SendMessageW(edit, EM_SETPASSWORDCHAR, MASK as usize, 0);
                }
                if i == 0 {
                    self.first.set(edit);
                    assert_ne!(
                        SetWindowSubclass(edit, Some(caret), 1, self as *const Self as usize),
                        0
                    );
                }
            }
        }
        unsafe fn change(&self, h: HWND) {
            let index = self.edits.get() % (2 * TYPE.len());
            let (at, end, c) = {
                let mut v = self.fields[0].borrow_mut();
                let n = v.len();
                if index < TYPE.len() {
                    let c = TYPE[index] as u16;
                    v.push(c);
                    (n, n, c)
                } else {
                    v.pop();
                    (n - 1, n, 0)
                }
            };
            if self.native {
                let edit = self.first.get();
                SendMessageW(edit, EM_SETSEL, at, end as isize);
                SendMessageW(edit, EM_REPLACESEL, 0, [c, 0].as_ptr() as LPARAM);
                if GetWindowTextLengthW(edit) as usize != self.fields[0].borrow().len() {
                    self.active.set(false);
                    KillTimer(h, 1);
                    return;
                }
                // No system caret for an unfocused EDIT. Draw the same static
                // caret as the custom renderer without stealing foreground focus.
                InvalidateRect(edit, null(), 0);
                UpdateWindow(edit);
            } else {
                let mut area = bounds(0);
                if self.cell {
                    InflateRect(&mut area, -4, -4);
                }
                InvalidateRect(h, &area, 0);
                UpdateWindow(h);
            }
            self.edits.set(self.edits.get() + 1);
        }
    }
    unsafe extern "system" fn caret(
        h: HWND,
        m: u32,
        w: WPARAM,
        l: LPARAM,
        _: usize,
        data: usize,
    ) -> LRESULT {
        let result = DefSubclassProc(h, m, w, l);
        if m == WM_PAINT || m == WM_PRINTCLIENT {
            let app = &*(data as *const App);
            let dc = if m == WM_PAINT { GetDC(h) } else { w as HDC };
            let prev = SelectObject(dc, app.font);
            app.cursor(dc, 0, 0, &app.value(0));
            SelectObject(dc, prev);
            if m == WM_PAINT {
                ReleaseDC(h, dc);
            }
        }
        result
    }

    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *const App;
        if p.is_null() {
            return DefWindowProcW(h, m, w, l);
        }
        let app = &*p;
        match m {
            START => {
                let ready = SetTimer(h, 1, 100, None) != 0;
                app.active.set(ready);
                return ready as isize;
            }
            STOP => {
                app.active.set(false);
                KillTimer(h, 1);
                return app.edits.get() as isize;
            }
            COUNT => return app.edits.get() as isize,
            WM_TIMER if w == 1 && app.active.get() => app.change(h),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                app.paint(dc, ps.rcPaint);
                EndPaint(h, &ps);
            }
            WM_PRINTCLIENT => {
                let mut r = RECT::default();
                GetClientRect(h, &mut r);
                app.paint(w as HDC, r);
            }
            WM_ERASEBKGND => return 1,
            WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
            WM_DESTROY => {
                KillTimer(h, 1);
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(h, m, w, l),
        }
        0
    }
    pub unsafe fn run() {
        let native = std::env::args().any(|a| a == "--native");
        let custom = std::env::args().any(|a| a == "--custom");
        if native == custom {
            return;
        }
        let pin = std::env::args().any(|a| a == "--pin");
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let module = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            lpszClassName: w!("JAuthXFields"),
            hInstance: module,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        assert_ne!(RegisterClassW(&class), 0);
        let (width, height) = if pin { (176, 41) } else { (680, 233) };
        let x = if native { 8 } else { width + 16 };
        let y = (GetSystemMetrics(SM_CYSCREEN) - height - 80).max(0);
        let title = if native {
            w!("Native fields")
        } else {
            w!("Custom fields")
        };
        let h = CreateWindowExW(
            WS_EX_NOACTIVATE,
            class.lpszClassName,
            title,
            WS_POPUP | WS_CLIPCHILDREN,
            x,
            y,
            width,
            height,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        assert!(!h.is_null());
        let font = CreateFontW(
            -14,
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
            w!("Consolas"),
        );
        assert!(!font.is_null());
        let fields = (0..if pin { 1 } else { 28 })
            .map(|i| {
                let s = if pin {
                    "1234"
                } else {
                    ["Studio", "DEMO00000000", "demo", "!"][i % 4]
                };
                RefCell::new(s.encode_utf16().collect())
            })
            .collect();
        let app = Box::new(App {
            native,
            cell: std::env::args().any(|a| a == "--cell"),
            pin,
            font,
            fields,
            first: Cell::new(null_mut()),
            edits: Cell::new(0),
            active: Cell::new(false),
        });
        SetWindowLongPtrW(h, GWLP_USERDATA, (&*app as *const App) as isize);
        if native {
            app.controls(h);
        }
        SetWindowPos(
            h,
            HWND_TOP,
            x,
            y,
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if IsWindow(h) != 0 {
            DestroyWindow(h);
        }
        DeleteObject(font);
    }
}
