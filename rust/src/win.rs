//! Win32 host. All display and list coordinates come from the same DPI-aware layout.
use crate::{millis, win_editor, Shared, State};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
    rc::Rc,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::{Gdi::*, GdiPlus::*},
        System::{
            DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*, Ole::CF_UNICODETEXT,
        },
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};
use zeroize::Zeroizing;
#[path = "win_paint.rs"]
mod paint;
use paint::Surface;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
const ZOOMS: [u32; 5] = [100, 125, 150, 175, 200];
const SAVED: u32 = WM_APP + 1;
const CLOSED: u32 = WM_APP + 2;
const EDIT: u32 = WM_APP + 3;
const CLOCK: usize = 1;
const FEEDBACK: usize = 2;
const LEAVE: u32 = 0x02a3; // WM_MOUSELEAVE
#[derive(Copy, Clone, PartialEq, Debug)]
enum Hit {
    Outside,
    Drag,
    Cycle(i32),
    Minimize,
    Close,
    Show,
    Edit,
    Copy,
    Next,
    Grip,
    Row(usize),
    Choose(usize),
    Zoom(u32),
    Dismiss,
    Scroll,
}

// Action, left, top, width. Labels and clicks share the 350 × 120 bezel geometry.
const MINIMIZE_KEY: (Hit, i32, i32, i32) = (Hit::Minimize, 288, 0, 28);
const BEZEL_KEYS: [(Hit, i32, i32, i32); 6] = [
    (Hit::Cycle(-1), 204, 0, 32),
    (Hit::Cycle(1), 240, 0, 32),
    MINIMIZE_KEY,
    (Hit::Close, 320, 0, 28),
    (Hit::Show, 14, 101, 72),
    (Hit::Edit, 242, 101, 52),
];
const KEY_HEIGHT: i32 = 19;

fn cycle_account(selected: usize, count: usize, step: i32) -> usize {
    (selected as i32 + step).rem_euclid(count.max(1) as i32) as usize
}

unsafe fn monitor_info(monitor: HMONITOR) -> MONITORINFO {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(monitor, &mut info) == 0 {
        info.rcMonitor = RECT {
            right: GetSystemMetrics(SM_CXSCREEN),
            bottom: GetSystemMetrics(SM_CYSCREEN),
            ..Default::default()
        };
        info.rcWork = info.rcMonitor;
    }
    info
}

#[derive(Clone, Copy)]
struct Layout {
    w: i32,
    h: i32,
    height: i32,
    row: i32,
    gap: i32,
    arrow: i32,
    max_scroll: i32,
    scale: f32,
}
impl Layout {
    fn new(z: u32, dpi: u32, n: usize, expanded: bool) -> Self {
        let scale = dpi as f32 / 96.;
        let zoom = z as f32 / 100.;
        let h = (80. * zoom * scale).round() as i32;
        let w = (h as f32 * 35. / 12.).round() as i32;
        let gap = (3. * scale).round() as i32;
        let row = (24. * zoom * scale).round() as i32 + gap;
        let arrow = (22. * zoom * scale).round() as i32;
        let total = if expanded && n != 0 {
            n as i32 * row + gap
        } else {
            0
        };
        let visible = total.min((220. * zoom * scale).round() as i32);
        Self {
            w,
            h,
            height: h + visible,
            row,
            gap,
            arrow,
            max_scroll: total - visible,
            scale: h as f32 / 120.,
        }
    }
    fn limit_list(mut self, height: i32) -> Self {
        let visible = self.height.min(height.max(self.h));
        self.max_scroll += self.height - visible;
        self.height = visible;
        self
    }
    fn startup_origin(self, saved: Option<(i32, i32)>, monitor: &MONITORINFO) -> (i32, i32) {
        let work = monitor.rcWork;
        let right = work.right - self.w;
        let bottom = work.bottom - self.height;
        if let Some((x, y)) = saved {
            // Compare the origin against limits instead of adding dimensions
            // to untrusted coordinates read from the preferences file.
            if (work.left..=right).contains(&x) && (work.top..=bottom).contains(&y) {
                return (x, y);
            }
        }
        let gap = self
            .height
            .min(right - work.left)
            .min(bottom - work.top)
            .max(0);
        (right.max(work.left) - gap, work.top + gap)
    }
    fn x(self, n: i32) -> i32 {
        (n as f32 * self.w as f32 / 350.).round() as i32
    }
    fn y(self, n: i32) -> i32 {
        (n as f32 * self.scale).round() as i32
    }
    fn rail(self) -> i32 {
        if self.max_scroll > 0 {
            self.gap * 3
        } else {
            0
        }
    }
    fn arrow_left(self) -> i32 {
        self.w - self.gap - self.rail() - self.arrow
    }
    fn thumb(self, scroll: i32) -> (i32, i32) {
        let ht = self.height - self.h;
        let len = (ht * ht / (ht + self.max_scroll).max(1))
            .max(5 * self.gap)
            .min(ht);
        (self.h + (ht - len) * scroll / self.max_scroll.max(1), len)
    }
    fn hit(self, x: i32, y: i32, scroll: i32, menu: bool, n: usize) -> Hit {
        if x < 0 || y < 0 || x >= self.w || y >= self.height {
            return Hit::Outside;
        }
        if y >= self.h {
            if menu {
                return Hit::Dismiss;
            }
            if x >= self.w - self.rail() {
                return Hit::Scroll;
            }
            let dy = y - self.h + scroll - self.gap;
            if dy < 0
                || dy % self.row >= self.row - self.gap
                || x < self.gap
                || x >= self.w - self.gap - self.rail()
            {
                return Hit::Outside;
            }
            let i = (dy / self.row) as usize;
            return if i >= n {
                Hit::Outside
            } else if x >= self.arrow_left() {
                Hit::Choose(i)
            } else if x < self.arrow_left() - self.gap {
                Hit::Row(i)
            } else {
                Hit::Outside
            };
        }
        let (x, y) = (x * 350 / self.w, y * 120 / self.h);
        if menu {
            return if (15..335).contains(&x) && (35..81).contains(&y) {
                Hit::Zoom(ZOOMS[((x - 15) / 64) as usize])
            } else {
                Hit::Dismiss
            };
        }
        for (action, left, top, width) in BEZEL_KEYS {
            if (left..left + width).contains(&x) && (top..top + KEY_HEIGHT).contains(&y) {
                return action;
            }
        }
        match (x, y) {
            (330.., 101..) => Hit::Grip,
            (251..=330, 25..=54) => Hit::Copy,
            (251..=330, 55..=85) => Hit::Next,
            _ => Hit::Drag,
        }
    }
}
#[derive(Copy, Clone)]
enum Drag {
    Resize(i32, i32, u32),
    Scroll(i32),
}
struct Screen {
    shared: Shared,
    surface: Surface,
    editor: Cell<HWND>,
    zoom: Cell<u32>,
    dpi: Cell<u32>,
    startup_height: Cell<i32>,
    position: Cell<Option<(i32, i32)>>,
    moving: Cell<bool>,
    expanded: Cell<bool>,
    next: Cell<bool>,
    menu: Cell<bool>,
    scroll: Cell<i32>,
    hover: Cell<Hit>,
    press: Cell<Hit>,
    drag: Cell<Option<Drag>>,
    copied: Cell<Option<usize>>,
    clock: Cell<Option<u64>>,
}
impl Screen {
    fn layout(&self) -> Layout {
        Layout::new(
            self.zoom.get(),
            self.dpi.get(),
            self.shared.borrow().vault.rows.len(),
            self.expanded.get(),
        )
        .limit_list(self.startup_height.get())
    }
    fn hit(&self, x: i32, y: i32) -> Hit {
        self.layout().hit(
            x,
            y,
            self.scroll.get(),
            self.menu.get(),
            self.shared.borrow().vault.rows.len(),
        )
    }
    unsafe fn dirty(&self, h: HWND) {
        self.surface.dirty.set(true);
        InvalidateRect(h, null(), 0);
    }
    unsafe fn resize(&self, h: HWND, origin: Option<(i32, i32)>) {
        self.startup_height.set(i32::MAX);
        let l = self.layout();
        self.scroll.set(self.scroll.get().min(l.max_scroll));
        self.hover.set(Hit::Outside);
        let (x, y) = origin.unwrap_or_default();
        SetWindowPos(
            h,
            null_mut(),
            x,
            y,
            l.w,
            l.height,
            SWP_NOACTIVATE | SWP_NOZORDER | if origin.is_none() { SWP_NOMOVE } else { 0 },
        );
        self.dirty(h);
    }
    unsafe fn remember_position(&self, h: HWND) {
        let Some(previous) = self.position.get() else {
            return;
        };
        if self.moving.get() || IsIconic(h) != 0 || IsZoomed(h) != 0 || IsWindowVisible(h) == 0 {
            return;
        }
        // WM_MOVE only carries signed 16-bit coordinates.
        let mut r = RECT::default();
        if GetWindowRect(h, &mut r) != 0 && (r.left, r.top) != previous {
            let point = (r.left, r.top);
            self.position.set(Some(point));
            self.shared.borrow().store.set_position(point);
        }
    }
    unsafe fn pause_clock(&self, h: HWND) {
        if self.clock.take().is_some() {
            KillTimer(h, CLOCK);
        }
    }
    unsafe fn schedule(&self, h: HWND) {
        // A queued WM_TIMER can survive KillTimer. Time and power broadcasts
        // also reach hidden windows, so neither may restart a paused clock.
        if IsWindowVisible(h) == 0 || IsIconic(h) != 0 {
            self.pause_clock(h);
            return;
        }
        let t = millis();
        let tick = t / 2000;
        let prev = self.clock.replace(Some(tick));
        SetTimer(h, CLOCK, 2000 - (t % 2000) as u32, None);
        if prev.is_none_or(|p| p / 15 != tick / 15) {
            self.dirty(h)
        } else if prev != Some(tick) {
            let l = self.layout();
            let band = RECT {
                left: l.x(34),
                top: l.y(88),
                right: l.x(305),
                bottom: l.y(98),
            };
            InvalidateRect(h, &band, 0);
        }
    }
    unsafe fn copy(&self, h: HWND, i: usize, next: bool) {
        let Some(value) = self
            .shared
            .borrow()
            .vault
            .rows
            .get(i)
            .map(|a| Zeroizing::new(a.copy(millis() / 1000, next)))
        else {
            return;
        };
        if !clipboard(h, &value) {
            MessageBoxW(
                h,
                w!("Cannot copy this value to the clipboard."),
                w!("jAuthX"),
                MB_ICONWARNING,
            );
            return;
        }
        self.copied.set(Some(i));
        SetTimer(h, FEEDBACK, 500, None);
    }
    fn select_account(&self, index: usize) {
        self.shared.borrow_mut().selected = index;
        self.next.set(false);
        self.copied.set(None);
    }
    unsafe fn activate(&self, h: HWND, hit: Hit) {
        self.menu.set(false);
        match hit {
            Hit::Choose(i) => self.select_account(i),
            Hit::Cycle(step) => {
                let index = {
                    let st = self.shared.borrow();
                    cycle_account(st.selected, st.vault.rows.len(), step)
                };
                self.select_account(index);
            }
            Hit::Minimize => {
                PostMessageW(h, WM_SYSCOMMAND, SC_MINIMIZE as usize, 0);
            }
            Hit::Close => {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }
            Hit::Edit => {
                let editor = win_editor::open(h, self.shared.clone());
                self.editor.set(editor);
            }
            Hit::Show => {
                self.expanded.set(!self.expanded.get());
                self.resize(h, None)
            }
            Hit::Next => self.next.set(!self.next.get()),
            Hit::Copy => {
                let i = self.shared.borrow().selected;
                self.copy(h, i, self.next.get())
            }
            Hit::Row(i) => self.copy(h, i, false),
            Hit::Zoom(z) => {
                self.zoom.set(z);
                self.shared.borrow().store.set_zoom(z);
                self.resize(h, None)
            }
            _ => (),
        }
        self.dirty(h)
    }
    unsafe fn down(&self, h: HWND, x: i32, y: i32) {
        let hit = self.hit(x, y);
        match hit {
            Hit::Drag => {
                ReleaseCapture();
                SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                return;
            }
            Hit::Grip => self.drag.set(Some(Drag::Resize(x, y, self.zoom.get()))),
            Hit::Scroll => {
                let l = self.layout();
                let (top, len) = l.thumb(self.scroll.get());
                self.drag
                    .set(Some(Drag::Scroll(if (top..top + len).contains(&y) {
                        y - top
                    } else {
                        len / 2
                    })));
                self.motion(h, x, y);
            }
            _ => self.press.set(hit),
        }
        SetCapture(h);
    }
    unsafe fn motion(&self, h: HWND, x: i32, y: i32) {
        let l = self.layout();
        match self.drag.get() {
            Some(Drag::Resize(sx, sy, z)) => {
                let (dx, dy) = ((x - sx) as f32, (y - sy) as f32);
                let dh = if dx.abs() >= dy.abs() {
                    dx * 12. / 35.
                } else {
                    dy
                };
                let value = (z as f32 + dh * 120. / self.dpi.get() as f32)
                    .round()
                    .clamp(100., 200.) as u32;
                if value != self.zoom.replace(value) {
                    self.resize(h, None)
                }
            }
            Some(Drag::Scroll(offset)) => {
                let track = l.height - l.h - l.thumb(0).1;
                self.set_scroll(
                    h,
                    (y - offset - l.h).clamp(0, track.max(0)) * l.max_scroll / track.max(1),
                );
            }
            None => {
                let hit = self.hit(x, y);
                if self.hover.replace(hit) != hit {
                    let mut e = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: h,
                        ..Default::default()
                    };
                    TrackMouseEvent(&mut e);
                    self.dirty(h)
                }
            }
        }
    }
    unsafe fn set_scroll(&self, h: HWND, offset: i32) {
        let n = offset.clamp(0, self.layout().max_scroll);
        if self.scroll.replace(n) != n {
            self.hover.set(Hit::Outside);
            self.dirty(h)
        }
    }
    fn end_drag(&self) {
        if matches!(self.drag.take(), Some(Drag::Resize(..))) {
            self.shared.borrow().store.set_zoom(self.zoom.get())
        }
    }
}
unsafe fn clipboard(h: HWND, s: &str) -> bool {
    if s.contains('\0') || OpenClipboard(h) == 0 {
        return false;
    }
    let value = Zeroizing::new(wide(s));
    let mem = GlobalAlloc(GMEM_MOVEABLE, value.len() * 2);
    let dest = if mem.is_null() {
        null_mut()
    } else {
        GlobalLock(mem)
    };
    let mut done = false;
    if !dest.is_null() {
        std::ptr::copy_nonoverlapping(value.as_ptr(), dest.cast(), value.len());
        GlobalUnlock(mem);
        done = EmptyClipboard() != 0 && !SetClipboardData(CF_UNICODETEXT as u32, mem).is_null()
    }
    if !done && !mem.is_null() {
        GlobalFree(mem);
    }
    CloseClipboard();
    done
}
unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Screen;
    if p.is_null() {
        return DefWindowProcW(h, msg, wp, lp);
    }
    // The Box lives until the message loop has exited. Win32 can dispatch
    // nested messages during a move, a resize or an editor dialog.
    let s = &*p;
    let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            s.surface.paint(s, dc);
            EndPaint(h, &ps);
        }
        WM_PRINTCLIENT => s.surface.paint(s, wp as HDC),
        WM_ERASEBKGND => return 1,
        WM_ENTERSIZEMOVE => s.moving.set(true),
        WM_EXITSIZEMOVE => {
            s.moving.set(false);
            s.remember_position(h);
        }
        WM_MOVE => s.remember_position(h),
        WM_DPICHANGED => {
            s.dpi.set((wp & 65535) as u32);
            let r = &*(lp as *const RECT);
            s.resize(h, Some((r.left, r.top)));
        }
        WM_TIMER if wp == FEEDBACK => {
            KillTimer(h, FEEDBACK);
            s.copied.set(None);
            s.dirty(h)
        }
        WM_TIMER if wp == CLOCK => s.schedule(h),
        WM_TIMECHANGE | WM_POWERBROADCAST => {
            s.schedule(h);
            return 1;
        }
        WM_WINDOWPOSCHANGED => {
            // Visibility is final here, unlike WM_SHOWWINDOW. Let Windows
            // dispatch WM_SIZE as usual when restoring from the taskbar.
            let flags = (*(lp as *const WINDOWPOS)).flags;
            if flags & SWP_HIDEWINDOW != 0 {
                s.pause_clock(h);
            } else if flags & SWP_SHOWWINDOW != 0 {
                s.schedule(h);
            }
            return DefWindowProcW(h, msg, wp, lp);
        }
        WM_SIZE if wp == SIZE_MINIMIZED as usize => s.pause_clock(h),
        WM_SIZE if s.clock.get().is_none() => s.schedule(h),
        WM_SIZE => s.dirty(h),
        WM_SETCURSOR if lp as u16 == HTCLIENT as u16 => {
            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            ScreenToClient(h, &mut pt);
            let cur = match s.hit(pt.x, pt.y) {
                Hit::Grip => IDC_SIZENWSE,
                Hit::Drag | Hit::Outside | Hit::Dismiss => IDC_ARROW,
                _ => IDC_HAND,
            };
            SetCursor(LoadCursorW(null_mut(), cur));
            return 1;
        }
        WM_LBUTTONDOWN => s.down(h, x, y),
        WM_LBUTTONUP => {
            let pressed = s.press.replace(Hit::Outside);
            s.end_drag();
            ReleaseCapture();
            if pressed != Hit::Outside && s.hit(x, y) == pressed {
                s.activate(h, pressed)
            }
        }
        WM_MOUSEMOVE => s.motion(h, x, y),
        WM_CAPTURECHANGED => {
            s.press.set(Hit::Outside);
            s.end_drag()
        }
        LEAVE => {
            s.hover.set(Hit::Outside);
            s.dirty(h)
        }
        WM_MOUSEWHEEL => {
            let lines = (wp >> 16) as i16 as i32;
            s.set_scroll(h, s.scroll.get() - s.layout().row * lines / 120)
        }
        WM_RBUTTONUP => {
            s.menu.set(!s.menu.get());
            s.dirty(h)
        }
        WM_KEYDOWN if wp == VK_ESCAPE as usize => {
            s.menu.set(false);
            s.dirty(h)
        }
        WM_ACTIVATE if wp & 65535 == 0 => {
            if s.menu.replace(false) {
                s.dirty(h)
            }
        }
        SAVED => {
            s.next.set(false);
            s.copied.set(None);
            s.resize(h, None)
        }
        CLOSED => s.editor.set(null_mut()),
        EDIT => s.activate(h, Hit::Edit),
        WM_DESTROY => {
            KillTimer(h, CLOCK);
            KillTimer(h, FEEDBACK);
            PostQuitMessage(0);
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(h, GWLP_USERDATA, 0);
            return DefWindowProcW(h, msg, wp, lp);
        }
        _ => return DefWindowProcW(h, msg, wp, lp),
    }
    0
}
unsafe fn start(state: State, expanded: bool) -> crate::model::Result<()> {
    // Do not create the display or its timer until startup authentication
    // succeeds. The first Save also determines the expanded window height.
    let gated = state.locked() || state.needs_setup();
    let shared = Rc::new(RefCell::new(state));
    if gated && !win_editor::startup(&shared)? {
        return Result::Ok(());
    }
    let zoom = shared.borrow().store.zoom();
    let saved = shared.borrow().store.position();
    let screen = Box::new(Screen {
        editor: Cell::new(null_mut()),
        zoom: Cell::new(zoom),
        dpi: Cell::new(GetDpiForSystem()),
        startup_height: Cell::new(i32::MAX),
        position: Cell::new(None),
        moving: Cell::new(false),
        expanded: Cell::new(expanded),
        next: Cell::new(false),
        menu: Cell::new(false),
        hover: Cell::new(Hit::Outside),
        scroll: Cell::new(0),
        press: Cell::new(Hit::Outside),
        drag: Cell::new(None),
        clock: Cell::new(None),
        copied: Cell::new(None),
        shared,
        surface: Surface::new()?,
    });
    let instance = GetModuleHandleW(null());
    let class = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: instance,
        hIcon: LoadIconW(instance, 1usize as _),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: w!("JAuthXNative"),
        ..Default::default()
    };
    if RegisterClassW(&class) == 0 {
        return Err("Cannot register window class.");
    }
    // Start hidden on the monitor containing the saved corner, so
    // GetDpiForWindow measures that monitor before we size the full layout.
    let (x, y) = saved.unwrap_or_default();
    let anchor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTOPRIMARY);
    let mut monitor = monitor_info(anchor);
    let title = if screen.shared.borrow().store.demo {
        w!("jAuthX Rust · Demo")
    } else {
        w!("jAuthX Rust")
    };
    let h = CreateWindowExW(
        WS_EX_APPWINDOW,
        class.lpszClassName,
        title,
        WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
        monitor.rcWork.left,
        monitor.rcWork.top,
        1,
        1,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    if h.is_null() {
        return Err("Cannot create the display.");
    }
    screen.dpi.set(GetDpiForWindow(h));
    let flags = SWP_NOACTIVATE | SWP_NOZORDER;
    if let Some((x, y)) = saved {
        let l = screen.layout();
        let bounds = RECT {
            left: x,
            top: y,
            right: x.saturating_add(l.w),
            bottom: y.saturating_add(l.height),
        };
        // Pick the largest overlap, or the primary monitor if disconnected.
        let target = MonitorFromRect(&bounds, MONITOR_DEFAULTTOPRIMARY);
        if target != anchor {
            monitor = monitor_info(target);
            SetWindowPos(
                h,
                null_mut(),
                monitor.rcWork.left,
                monitor.rcWork.top,
                1,
                1,
                flags,
            );
            screen.dpi.set(GetDpiForWindow(h));
        }
    }
    let work = monitor.rcWork;
    screen.startup_height.set(work.bottom - work.top);
    let l = screen.layout();
    let (x, y) = l.startup_origin(saved, &monitor);
    if SetWindowPos(h, null_mut(), x, y, l.w, l.height, flags) == 0 {
        DestroyWindow(h);
        return Err("Cannot position the display.");
    }
    SetWindowLongPtrW(h, GWLP_USERDATA, (&*screen as *const Screen) as isize);
    ShowWindow(h, SW_SHOWNORMAL);
    screen.position.set(Some((x, y)));
    if screen.clock.get().is_none() {
        screen.schedule(h);
    }
    if screen.shared.borrow().vault.rows.is_empty() {
        PostMessageW(h, EDIT, 0, 0);
    }
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        if !win_editor::pretranslate(screen.editor.get(), &msg) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    if IsWindow(h) != 0 {
        DestroyWindow(h);
    }
    Result::Ok(())
}
pub fn run(state: crate::model::Result<State>, expanded: bool) {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut token = 0;
        let rc = GdiplusStartup(
            &mut token,
            &GdiplusStartupInput {
                GdiplusVersion: 1,
                ..Default::default()
            },
            null_mut(),
        );
        let result = if rc != 0 {
            Err("Cannot start Windows graphics.")
        } else {
            let r = state.and_then(|v| start(v, expanded));
            GdiplusShutdown(token);
            r
        };
        if let Err(e) = result {
            let msg = wide(&format!("{e}\nYour data has not been replaced."));
            MessageBoxW(null_mut(), msg.as_ptr(), w!("jAuthX Rust"), MB_ICONERROR);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_checks_every_edge_and_the_current_dpi() {
        let mut monitor = MONITORINFO {
            rcMonitor: RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            ..Default::default()
        };
        monitor.rcWork = RECT {
            top: 40,
            bottom: 1040,
            ..monitor.rcMonitor
        };
        let l = Layout::new(100, 144, 7, false);
        assert_eq!(l.startup_origin(None, &monitor), (1450, 160));
        for p in [(0, 40), (1570, 920), (400, 200)] {
            assert_eq!(l.startup_origin(Some(p), &monitor), p);
        }
        for p in [
            (-1, 40),
            (0, 39),
            (1571, 40),
            (0, 921),
            (i32::MAX, i32::MIN),
        ] {
            assert_eq!(l.startup_origin(Some(p), &monitor), (1450, 160));
        }

        monitor.rcWork = RECT {
            left: -1910,
            top: -220,
            right: -10,
            bottom: 780,
        };
        let p = Some((-710, 540));
        let retina = Layout::new(150, 192, 7, false);
        assert_eq!(retina.startup_origin(p, &monitor), (-710, 540));
        let outside = Some((-709, 540));
        assert_eq!(l.startup_origin(outside, &monitor), (-709, 540));
        assert_eq!(retina.startup_origin(outside, &monitor), (-950, 20));
    }

    #[test]
    fn expanded_restore_uses_full_height_and_equal_insets() {
        let mut monitor = MONITORINFO {
            rcWork: RECT {
                left: 0,
                top: 40,
                right: 1920,
                bottom: 1040,
            },
            ..Default::default()
        };
        let l = Layout::new(150, 96, 7, true);
        let saved = Some((1570, 920));
        assert_eq!(l.height, 396);
        assert_eq!(l.startup_origin(None, &monitor), (1174, 436));
        assert_eq!(l.startup_origin(saved, &monitor), (1174, 436));
        monitor.rcWork.right = 500;
        assert_eq!(l.startup_origin(saved, &monitor), (0, 190));
        monitor.rcWork.bottom = 520;
        assert_eq!(l.startup_origin(saved, &monitor), (66, 124));
        monitor.rcWork.bottom = 350;
        let limited = l.limit_list(310);
        assert_eq!(limited.startup_origin(saved, &monitor), (150, 40));
        assert_eq!((limited.height, limited.max_scroll), (310, 86));
        assert_eq!(
            limited.hit(20, 300, limited.max_scroll, false, 7),
            Hit::Row(6)
        );
    }

    #[test]
    fn lcd_surface_lifetime() {
        unsafe {
            let mut token = 0;
            let input = GdiplusStartupInput {
                GdiplusVersion: 1,
                ..Default::default()
            };
            assert_eq!(GdiplusStartup(&mut token, &input, null_mut()), 0);
            for _ in 0..3 {
                drop(Surface::new().unwrap());
            }
            GdiplusShutdown(token);
        }
    }

    #[test]
    fn both_arrows_wrap_at_the_ends() {
        for n in [0usize, 1, 2, 7, 500] {
            assert_eq!(cycle_account(0, n, -1), n.saturating_sub(1));
            assert_eq!(cycle_account(n.saturating_sub(1), n, 1), 0);
            for i in 0..n {
                assert_eq!(cycle_account(cycle_account(i, n, -1), n, 1), i);
            }
        }
    }

    #[test]
    fn sizes_and_actions() {
        for (z, dpi, width, height) in [
            (100, 96, 233, 80),
            (150, 96, 350, 120),
            (100, 144, 350, 120),
            (200, 96, 467, 160),
            (150, 192, 700, 240),
        ] {
            let l = Layout::new(z, dpi, 7, true);
            assert_eq!((l.w, l.h), (width, height));
            for (x, y, action) in [
                (275, 40, Hit::Copy),
                (280, 70, Hit::Next),
                (220, 10, Hit::Cycle(-1)),
                (238, 10, Hit::Drag),
                (257, 10, Hit::Cycle(1)),
                (286, 10, Hit::Drag),
                (302, 10, Hit::Minimize),
                (318, 10, Hit::Drag),
                (334, 10, Hit::Close),
                (192, 10, Hit::Drag),
                (198, 111, Hit::Drag),
                (9, 109, Hit::Drag),
                (24, 109, Hit::Show),
                (82, 109, Hit::Show),
                (90, 109, Hit::Drag),
                (264, 110, Hit::Edit),
                (344, 116, Hit::Grip),
            ] {
                assert_eq!(l.hit(l.x(x), l.y(y), 0, false, 7), action);
            }
            for i in 0..7 {
                let y = l.h + l.gap + l.row * i + l.row / 2;
                assert_eq!(l.hit(l.w / 2, y, 0, false, 7), Hit::Row(i as usize));
                assert_eq!(
                    l.hit(l.arrow_left() + 2, y, 0, false, 7),
                    Hit::Choose(i as usize)
                );
            }
        }
        let l = Layout::new(150, 96, 7, true);
        assert_eq!(l.height, 396);
        let l = Layout::new(150, 96, 500, true);
        assert_eq!(
            l.hit(10, l.height - 10, l.max_scroll, false, 500),
            Hit::Row(499)
        );
        assert_eq!(l.hit(l.w - 1, l.height - 10, 0, false, 500), Hit::Scroll);
        assert_eq!(l.hit(316, 60, 0, true, 500), Hit::Zoom(200));
    }
}
