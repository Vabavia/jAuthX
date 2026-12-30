//! The cached face includes the hand-drawn account list and zoom menu.
//! Only the progress stripe changes between two 30-second TOTP boundaries.
use super::*;
const DARK: u32 = 0x222531;
const INK: u32 = 0x20222b;
const HILITE: u32 = 0xb1cc57;
const GRAY: u32 = 0x969696;
const RED: u32 = 0x960000;
const FONT: &[u8] = include_bytes!("../../JAuth/fonts/digital.ttf");
struct Buffer {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    w: i32,
    h: i32,
}
impl Buffer {
    unsafe fn create(dc: HDC, w: i32, h: i32) -> Option<Self> {
        let back = CreateCompatibleDC(dc);
        if back.is_null() {
            return None;
        }
        let bitmap = CreateCompatibleBitmap(dc, w, h);
        if bitmap.is_null() {
            DeleteDC(back);
            return None;
        }
        let old = SelectObject(back, bitmap);
        Some(Self {
            dc: back,
            bitmap,
            old,
            w,
            h,
        })
    }
}
impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
pub(super) struct Surface {
    base: RefCell<Option<Buffer>>,
    pub(super) dirty: Cell<bool>,
    period: Cell<u64>,
    art: *mut GpBitmap,
    _pixels: Vec<u8>,
    fonts: *mut GpFontCollection,
    // Borrowed from GdipGetFontCollectionFamilyList for the collection's lifetime.
    lcd: *mut GpFontFamily,
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            if !self.fonts.is_null() {
                GdipDeletePrivateFontCollection(&mut self.fonts);
            }
            if !self.art.is_null() {
                GdipDisposeImage(self.art.cast());
            }
        }
    }
}
fn color(rgb: u32) -> u32 {
    rgb.swap_bytes() >> 8
}
unsafe fn fill(dc: HDC, r: RECT, c: u32, round: i32) {
    let brush = CreateSolidBrush(color(c));
    if round == 0 {
        FillRect(dc, &r, brush);
    } else {
        let old = SelectObject(dc, brush);
        let pen = SelectObject(dc, GetStockObject(NULL_PEN));
        RoundRect(dc, r.left, r.top, r.right, r.bottom, round, round);
        SelectObject(dc, pen);
        SelectObject(dc, old);
    }
    DeleteObject(brush);
}
fn rect(x: i32, y: i32, right: i32, bottom: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right,
        bottom,
    }
}
unsafe fn font(height: i32) -> HFONT {
    CreateFontW(
        -height,
        0,
        0,
        0,
        FW_BOLD as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET as _,
        0,
        0,
        CLEARTYPE_QUALITY as _,
        0,
        w!("Consolas"),
    )
}
unsafe fn label(dc: HDC, s: &str, mut r: RECT, fg: u32, align: u32) {
    let u = wide(s);
    SetTextColor(dc, color(fg));
    SetBkMode(dc, TRANSPARENT as i32);
    DrawTextW(
        dc,
        u.as_ptr(),
        (u.len() - 1) as i32,
        &mut r,
        DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS | align,
    );
}
unsafe fn line(dc: HDC, points: &[(i32, i32)], stroke: i32, fg: u32) {
    let pen = CreatePen(PS_SOLID, stroke.max(1), color(fg));
    let old = SelectObject(dc, pen);
    MoveToEx(dc, points[0].0, points[0].1, null_mut());
    for &(x, y) in &points[1..] {
        LineTo(dc, x, y);
    }
    SelectObject(dc, old);
    DeleteObject(pen);
}
unsafe fn triangle(dc: HDC, points: [POINT; 3], fg: u32) {
    let brush = CreateSolidBrush(color(fg));
    let old = SelectObject(dc, brush);
    let pen = SelectObject(dc, GetStockObject(NULL_PEN));
    Polygon(dc, points.as_ptr(), 3);
    SelectObject(dc, pen);
    SelectObject(dc, old);
    DeleteObject(brush);
}
impl Surface {
    pub(super) unsafe fn new() -> crate::model::Result<Self> {
        const ERR: &str = "Cannot load the LCD screen or its font.";
        let img = image::load_from_memory(include_bytes!("../../JAuth/logo/lcd3.png"))
            .map_err(|_| ERR)?
            .into_rgba8();
        let (w, h) = img.dimensions();
        let mut pixels = img.into_raw();
        for p in pixels.chunks_exact_mut(4) {
            p.swap(0, 2)
        }
        let mut s = Self {
            base: RefCell::new(None),
            dirty: Cell::new(true),
            period: Cell::new(0),
            art: null_mut(),
            _pixels: pixels,
            fonts: null_mut(),
            lcd: null_mut(),
        };
        let mut n = 0;
        // 0x26200a = GDI+ PixelFormat32bppARGB. The bitmap borrows the BGRA bytes.
        if GdipCreateBitmapFromScan0(
            w as i32,
            h as i32,
            w as i32 * 4,
            0x26200a,
            s._pixels.as_ptr(),
            &mut s.art,
        ) != 0
            || GdipNewPrivateFontCollection(&mut s.fonts) != 0
            || GdipPrivateAddMemoryFont(s.fonts, FONT.as_ptr().cast(), FONT.len() as i32) != 0
            || GdipGetFontCollectionFamilyList(s.fonts, 1, &mut s.lcd, &mut n) != 0
            || n != 1
        {
            return Err(ERR);
        }
        Result::Ok(s)
    }
    unsafe fn outline(&self, s: &str) -> *mut GpPath {
        let mut p = null_mut();
        let value = wide(s);
        if GdipCreatePath(FillModeWinding, &mut p) == 0 {
            GdipAddPathStringI(
                p,
                value.as_ptr(),
                (value.len() - 1) as i32,
                self.lcd,
                0,
                100.,
                &Rect::default(),
                null(),
            );
        }
        p
    }
    unsafe fn lcd(
        &self,
        g: *mut GpGraphics,
        s: &str,
        sample: &str,
        [x, y, w, h]: [f32; 4],
        fg: u32,
    ) {
        let p = self.outline(s);
        let template = if s == sample { p } else { self.outline(sample) };
        let mut b = RectF::default();
        GdipGetPathWorldBounds(template, &mut b, null(), null());
        if template != p {
            GdipDeletePath(template);
        }
        if b.Width > 0. && b.Height > 0. {
            let (sx, sy) = (w / b.Width, h / b.Height);
            let mut matrix = null_mut();
            let mut brush = null_mut();
            GdipCreateMatrix2(sx, 0., 0., sy, x - b.X * sx, y - b.Y * sy, &mut matrix);
            GdipTransformPath(p, matrix);
            GdipCreateSolidFill(0xff000000 | fg, &mut brush);
            GdipFillPath(g, brush.cast(), p);
            GdipDeleteBrush(brush.cast());
            GdipDeleteMatrix(matrix);
        }
        GdipDeletePath(p);
    }
    unsafe fn context(dc: HDC, l: Layout) -> *mut GpGraphics {
        let mut g = null_mut();
        GdipCreateFromHDC(dc, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipScaleWorldTransform(g, l.w as f32 / 350., l.scale, MatrixOrderAppend);
        g
    }
    pub(super) unsafe fn paint(&self, s: &Screen, dc: HDC) {
        let l = s.layout();
        let mut slot = self.base.borrow_mut();
        if slot.as_ref().is_none_or(|b| b.w != l.w || b.h != l.height) {
            *slot = Buffer::create(dc, l.w, l.height);
            self.dirty.set(true);
        }
        let Some(base) = slot.as_ref() else { return };
        let t = millis() / 1000;
        if self.dirty.replace(false) || self.period.get() != t / 30 {
            self.period.set(t / 30);
            self.face(s, base.dc, l, t);
            if l.height > l.h {
                rows(s, base.dc, l, t);
            }
        }
        BitBlt(dc, 0, 0, l.w, l.height, base.dc, 0, 0, SRCCOPY);
        let g = Self::context(dc, l);
        self.lcd(
            g,
            &"-".repeat(15 - (t % 30 / 2) as usize),
            "---------------",
            [37., 91., 264., 3.],
            0,
        );
        GdipDeleteGraphics(g);
    }
    unsafe fn face(&self, s: &Screen, dc: HDC, l: Layout, t: u64) {
        let st = s.shared.borrow();
        let current = st.vault.rows.get(st.selected);
        let title = current.map_or("Set up accounts", |a| a.name.as_str());
        let g = Self::context(dc, l);
        GdipDrawImageRectI(g, self.art.cast(), 0, 0, 350, 120);
        // Reuse the unlabelled right-arrow button from the 2x artwork.
        let (_, x, y, w) = MINIMIZE_KEY;
        GdipDrawImageRectRectI(
            g,
            self.art.cast(),
            x,
            y,
            w,
            KEY_HEIGHT,
            480,
            0,
            64,
            2 * KEY_HEIGHT,
            UnitPixel,
            null(),
            0,
            null_mut(),
        );
        let fg = if s.next.get() { RED } else { 0 };
        let digits = current.map_or_else(
            || "--- ---".into(),
            |a| {
                let code = a.code(t, s.next.get());
                format!("{} {}", &code[..3], &code[3..])
            },
        );
        self.lcd(g, &digits, "888 888", [36., 38., 199., 42.], fg);
        self.lcd(
            g,
            "Copy",
            "Copy",
            [263., 33., 46., 17.],
            if s.copied.get() == Some(st.selected) {
                RED
            } else {
                0
            },
        );
        self.lcd(g, "Next", "Next", [263., 61., 46., 17.], fg);
        if let Some(a) = current {
            for (x, affix) in [(26, &a.prefix), (245, &a.suffix)] {
                if affix.is_empty() {
                    continue;
                }
                let mut pen = null_mut();
                GdipCreatePen1(0xff000000 | fg, 1.4, UnitPixel, &mut pen);
                for (dx, dy) in [(0, 5), (4, 2), (4, -2)] {
                    GdipDrawLineI(g, pen, x - dx, 75 - dy, x + dx, 75 + dy);
                }
                GdipDeletePen(pen);
            }
        }
        GdipDeleteGraphics(g);
        let f = font(l.y(16));
        let prev = SelectObject(dc, f);
        let region = |x, y, w, h| rect(l.x(x), l.y(y), l.x(x + w), l.y(y + h));
        let hover = |hit| if hit == s.hover.get() { 0xb4b4b4 } else { GRAY };
        let p = |x, y| POINT {
            x: l.x(x),
            y: l.y(y),
        };
        label(dc, title, region(22, 0, 177, KEY_HEIGHT), GRAY, DT_LEFT);
        for (action, x, y, w) in BEZEL_KEYS {
            let text = match action {
                Hit::Cycle(-1) => "<",
                Hit::Cycle(1) => ">",
                Hit::Minimize => {
                    fill(dc, region(x + (w - 10) / 2, y + 9, 10, 2), hover(action), 0);
                    continue;
                }
                Hit::Close => "x",
                Hit::Edit => "Edit",
                Hit::Show if s.expanded.get() => "Hide",
                Hit::Show => "Show",
                _ => unreachable!(),
            };
            // Leave room for the triangle on the right of Show and Hide.
            let width = if action == Hit::Show {
                let cx = x + w - 11;
                let (base, tip) = if s.expanded.get() { (13, 7) } else { (7, 13) };
                triangle(
                    dc,
                    [p(cx - 4, y + base), p(cx + 4, y + base), p(cx, y + tip)],
                    hover(action),
                );
                w - 16
            } else {
                w
            };
            label(
                dc,
                text,
                region(x, y, width, KEY_HEIGHT),
                hover(action),
                DT_CENTER,
            );
        }
        triangle(
            dc,
            [p(333, 117), p(346, 104), p(346, 117)],
            hover(Hit::Grip),
        );
        if s.menu.get() {
            fill(dc, region(15, 35, 320, 46), 0x242733, l.y(8));
            for (i, z) in ZOOMS.into_iter().enumerate() {
                let c = if s.hover.get() == Hit::Zoom(z) {
                    0xffffff
                } else if s.zoom.get() == z {
                    0xc1da59
                } else {
                    0xdddddd
                };
                label(
                    dc,
                    &format!("{z}%"),
                    region(15 + i as i32 * 64, 35, 64, 46),
                    c,
                    DT_CENTER,
                );
            }
        }
        SelectObject(dc, prev);
        DeleteObject(f);
    }
}

unsafe fn rows(s: &Screen, dc: HDC, l: Layout, t: u64) {
    let save = SaveDC(dc);
    IntersectClipRect(dc, 0, l.h, l.w, l.height);
    fill(dc, rect(0, l.h, l.w, l.height), DARK, 0);
    let f = font((16.5 * l.scale).round() as i32);
    SelectObject(dc, f);
    let st = s.shared.borrow();
    let first = s.scroll.get() / l.row;
    let start = l.h + l.gap - s.scroll.get() % l.row;
    let right = l.arrow_left() - l.gap;
    let half = (l.gap + right) / 2;
    let pad = l.x(7);
    for (j, a) in st.vault.rows.iter().skip(first as usize).enumerate() {
        let y = start + j as i32 * l.row;
        if y >= l.height {
            break;
        }
        let i = first as usize + j;
        let bottom = y + l.row - l.gap;
        let bg = |hit, selected| {
            if selected {
                HILITE
            } else if s.hover.get() == hit {
                0xd9e3bc
            } else {
                0xe9e9eb
            }
        };
        let active = st.selected == i;
        fill(
            dc,
            rect(l.gap, y, right, bottom),
            bg(Hit::Row(i), s.copied.get() == Some(i)),
            2 * l.gap,
        );
        fill(
            dc,
            rect(l.arrow_left(), y, l.w - l.gap - l.rail(), bottom),
            bg(Hit::Choose(i), active),
            2 * l.gap,
        );
        let side = |v: &str| if v.is_empty() { " " } else { "*" };
        let code = format!("{}{}{}", side(&a.prefix), a.code(t, false), side(&a.suffix));
        label(
            dc,
            &a.name,
            rect(l.gap + pad, y, half, bottom),
            INK,
            DT_LEFT,
        );
        label(dc, &code, rect(half, y, right - pad, bottom), INK, DT_RIGHT);
        let cx = l.arrow_left() + l.arrow / 2;
        let cy = (y + bottom) / 2;
        let (dx, dy) = (l.x(5), l.y(6));
        if active {
            line(
                dc,
                &[(cx - dx, cy), (cx - dx / 3, cy + dy), (cx + dx, cy - dy)],
                l.y(2),
                INK,
            );
        } else {
            line(
                dc,
                &[
                    (cx - dx, cy - dy + dx),
                    (cx, cy - dy),
                    (cx + dx, cy - dy + dx),
                ],
                l.y(2),
                INK,
            );
            line(dc, &[(cx, cy - dy), (cx, cy + dy)], l.y(2), INK);
        }
    }
    if l.max_scroll > 0 {
        let (top, len) = l.thumb(s.scroll.get());
        fill(
            dc,
            rect(l.w - l.rail(), top, l.w - l.gap, top + len),
            GRAY,
            2 * l.gap,
        );
    }
    RestoreDC(dc, save);
    DeleteObject(f);
}
