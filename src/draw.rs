use std::{cell::RefCell, collections::HashMap, ptr::null_mut};
use windows::{Win32::UI::Shell::SHCreateMemStream, core::Interface};
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::{Gdi::*, GdiPlus::*},
};

pub type Box2 = [i32; 4];
pub fn inside([x, y, w, h]: Box2, (a, b): (i32, i32)) -> bool {
    a >= x && a < x + w && b >= y && b < y + h
}
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn rgb(c: u32) -> u32 {
    c.swap_bytes() >> 8
}
pub fn px(n: i32, dpi: i32) -> i32 {
    (n * dpi + 48) / 96
}
pub fn logical(n: i32, dpi: i32) -> i32 {
    n * 96 / dpi
}

macro_rules! photos { ($($id:literal),*) => {[$(include_bytes!(concat!("../assets/",$id,".jpg")) as &[u8]),*]} }
pub(crate) const PHOTOS: [&[u8]; 29] = photos!(
    "night-drive",
    "ambient",
    "hip-hop",
    "lo-fi",
    "dance",
    "jazz",
    "indie",
    "festival",
    "crowd",
    "mic",
    "acoustic",
    "soul",
    "confetti",
    "stage",
    "chill",
    "ocean",
    "holiday",
    "armstrong",
    "ellington",
    "harbor",
    "haze",
    "lake",
    "galaxy",
    "neon",
    "downtown",
    "golden",
    "dawn",
    "stars",
    "studio"
);
struct Photo(HBITMAP);
impl Drop for Photo {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.0);
        }
    }
}

#[derive(Default)]
pub struct Resources {
    _private_fonts: crate::typeface::Fonts,
    digits: RefCell<HashMap<i32, Option<crate::typeface::Numerals>>>,
    fonts: RefCell<HashMap<(i32, i32, bool), HFONT>>,
    photos: RefCell<HashMap<(usize, i32, i32, u8), Photo>>,
    covers: RefCell<HashMap<(String, i32, i32), Photo>>,
}

pub unsafe fn surface(dc: HDC, w: i32, h: i32) -> HBITMAP {
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut bits = null_mut();
    unsafe { CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0) }
}
impl Resources {
    pub fn discard_photos(&self) {
        self.photos.borrow_mut().clear();
        self.covers.borrow_mut().clear();
    }
    pub fn font(&self, height: i32, weight: i32, icon: bool) -> HFONT {
        *self
            .fonts
            .borrow_mut()
            .entry((height, weight, icon))
            .or_insert_with(|| unsafe {
                let (name, weight) = if icon {
                    ("Segoe Fluent Icons", 400)
                } else if weight >= 650 {
                    ("Space Grotesk", 700)
                } else if weight >= 450 {
                    ("Plus Jakarta Sans Medium", 500)
                } else {
                    ("Plus Jakarta Sans", 400)
                };
                CreateFontW(
                    -height,
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as _,
                    0,
                    0,
                    CLEARTYPE_QUALITY as _,
                    0,
                    wide(name).as_ptr(),
                )
            })
    }
}
impl Drop for Resources {
    fn drop(&mut self) {
        for font in self.fonts.get_mut().values() {
            unsafe {
                DeleteObject(*font);
            }
        }
    }
}
pub struct Canvas<'a> {
    pub dc: HDC,
    pub dpi: i32,
    pub res: &'a Resources,
}
impl Canvas<'_> {
    fn rect(&self, [x, y, w, h]: Box2) -> RECT {
        let p = |a| px(a, self.dpi);
        RECT {
            left: p(x),
            top: p(y),
            right: p(x + w),
            bottom: p(y + h),
        }
    }
    pub fn fill(&self, b: Box2, c: u32) {
        unsafe {
            SetDCBrushColor(self.dc, rgb(c));
            FillRect(self.dc, &self.rect(b), GetStockObject(DC_BRUSH));
        }
    }
    pub fn clip(&self, b: Box2) {
        let r = self.rect(b);
        unsafe {
            IntersectClipRect(self.dc, r.left, r.top, r.right, r.bottom);
        }
    }
    pub fn unclip(&self) {
        unsafe {
            SelectClipRgn(self.dc, null_mut());
        }
    }
    // Scale each JPEG once per target size. Release the decoder and its full
    // resolution buffers immediately, and blit only the visible part on scroll.
    pub fn photo(&self, b: Box2, radius: i32, i: usize) {
        self.image(b, radius, i, 0, 0.)
    }
    pub fn cover(&self, b: Box2, radius: i32, url: Option<&str>, fallback: usize, hwnd: usize) {
        let Some(url) = url.filter(|u| !u.is_empty()) else {
            self.photo(b, radius, fallback);
            return;
        };
        let rect = self.rect(b);
        let (x, y, w, h) = (rect.left, rect.top, px(b[2], self.dpi), px(b[3], self.dpi));
        if w < 1 || h < 1 {
            return;
        }
        unsafe {
            if RectVisible(self.dc, &rect) == 0 {
                return;
            }
            let key = (url.to_string(), w, h);
            let mut cache = self.res.covers.borrow_mut();
            if !cache.contains_key(&key) {
                if let Some(bytes) = crate::artwork::get_or_fetch(url, hwnd) {
                    let src = CreateCompatibleDC(self.dc);
                    let bmp = surface(self.dc, w, h);
                    let old = SelectObject(src, bmp);
                    let mut ok = false;
                    if let Some(stream) = SHCreateMemStream(Some(&bytes)) {
                        let mut img = null_mut();
                        if GdipLoadImageFromStream(stream.as_raw(), &mut img) == 0 {
                            let mut g = null_mut();
                            GdipCreateFromHDC(src, &mut g);
                            GdipSetInterpolationMode(g, InterpolationModeHighQualityBilinear);
                            GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
                            let side = w.max(h);
                            GdipDrawImageRectI(g, img, (w - side) / 2, (h - side) / 2, side, side);
                            GdipDeleteGraphics(g);
                            GdipDisposeImage(img);
                            ok = true;
                        }
                    }
                    SelectObject(src, old);
                    DeleteDC(src);
                    if ok {
                        cache.insert(key.clone(), Photo(bmp));
                    } else {
                        DeleteObject(bmp);
                        drop(cache);
                        self.photo(b, radius, fallback);
                        return;
                    }
                } else {
                    drop(cache);
                    self.photo(b, radius, fallback);
                    return;
                }
            }
            let photo = &cache[&key];
            let src = CreateCompatibleDC(self.dc);
            let old = SelectObject(src, photo.0);
            let d = px(radius * 2, self.dpi);
            let clip = CreateRoundRectRgn(x, y, x + w + 1, y + h + 1, d, d);
            let save = SaveDC(self.dc);
            let mut origin = windows_sys::Win32::Foundation::POINT::default();
            GetViewportOrgEx(self.dc, &mut origin);
            OffsetRgn(clip, origin.x, origin.y);
            ExtSelectClipRgn(self.dc, clip, RGN_AND);
            BitBlt(self.dc, x, y, w, h, src, 0, 0, SRCCOPY);
            RestoreDC(self.dc, save);
            DeleteObject(clip);
            SelectObject(src, old);
            DeleteDC(src);
        }
    }
    pub fn banner(&self, b: Box2) {
        self.image(b, 12, 0, 1, 0.)
    }
    pub fn card(&self, b: Box2, i: usize, hover: f32) {
        self.image(b, 10, i, 2, hover);
        self.stroke(b, 10, 0x14ffffff, 1.);
        if hover > 0. {
            let [x, y, w, h] = b;
            self.stroke(
                [x - 1, y - 1, w + 2, h + 2],
                11,
                ((hover * 45.) as u32) << 24 | 0xf59b00,
                3.,
            );
            self.stroke(b, 10, ((hover * 240.) as u32) << 24 | 0xf59b00, 1.5);
        }
    }
    fn image(&self, b: Box2, radius: i32, i: usize, shade: u8, zoom: f32) {
        let rect = self.rect(b);
        let (x, y, w, h) = (rect.left, rect.top, px(b[2], self.dpi), px(b[3], self.dpi));
        if w < 1 || h < 1 {
            return;
        }
        unsafe {
            if RectVisible(self.dc, &rect) == 0 {
                return;
            }
            let mut cache = self.res.photos.borrow_mut();
            let src = CreateCompatibleDC(self.dc);
            let photo = cache.entry((i, w, h, shade)).or_insert_with(|| {
                let bmp = surface(self.dc, w, h);
                let old = SelectObject(src, bmp);
                if let Some(stream) = SHCreateMemStream(Some(PHOTOS[i])) {
                    let mut img = null_mut();
                    if GdipLoadImageFromStream(stream.as_raw(), &mut img) == 0 {
                        let mut g = null_mut();
                        GdipCreateFromHDC(src, &mut g);
                        GdipSetInterpolationMode(g, InterpolationModeHighQualityBilinear);
                        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
                        let (iw, ih) = if i == 0 {
                            (w.max(h * 1600 / 520), h.max(w * 520 / 1600))
                        } else if (16..19).contains(&i) {
                            (w, w * [5152, 388, 807][i - 16] / [4936, 311, 658][i - 16])
                        } else {
                            (w.max(h), w.max(h))
                        };
                        GdipDrawImageRectI(g, img, (w - iw) / 2, (h - ih) / 2, iw, ih);
                        if shade != 0 {
                            let hero = shade == 1;
                            let (colors, at) = if hero {
                                ([0xeb0d0d0d, 0x8c0d0d0d, 0x260d0d0d], [0., 0.55, 1.])
                            } else {
                                ([0x590d0d0d, 0x590d0d0d, 0xda0d0d0d], [0., 0.46, 1.])
                            };
                            let mut brush = null_mut();
                            GdipCreateLineBrushFromRectI(
                                &Rect {
                                    X: 0,
                                    Y: 0,
                                    Width: w,
                                    Height: h,
                                },
                                colors[0],
                                colors[2],
                                if hero {
                                    LinearGradientModeHorizontal
                                } else {
                                    LinearGradientModeVertical
                                },
                                WrapModeTile,
                                &mut brush,
                            );
                            GdipSetLinePresetBlend(brush, colors.as_ptr(), at.as_ptr(), 3);
                            GdipFillRectangleI(g, brush.cast(), 0, 0, w, h);
                            GdipDeleteBrush(brush.cast());
                        }
                        GdipDeleteGraphics(g);
                        GdipDisposeImage(img);
                    }
                }
                SelectObject(src, old);
                Photo(bmp)
            });
            let old = SelectObject(src, photo.0);
            let d = px(radius * 2, self.dpi);
            let clip = CreateRoundRectRgn(x, y, x + w + 1, y + h + 1, d, d);
            let save = SaveDC(self.dc);
            // Regions use device coordinates, including partial player-bar paints.
            let mut origin = windows_sys::Win32::Foundation::POINT::default();
            GetViewportOrgEx(self.dc, &mut origin);
            OffsetRgn(clip, origin.x, origin.y);
            ExtSelectClipRgn(self.dc, clip, RGN_AND);
            let margin = (w as f32 * zoom * 0.015).round() as i32;
            if margin > 0 {
                SetStretchBltMode(self.dc, HALFTONE);
                SetBrushOrgEx(self.dc, 0, 0, null_mut());
                StretchBlt(
                    self.dc,
                    x,
                    y,
                    w,
                    h,
                    src,
                    margin,
                    margin,
                    w - 2 * margin,
                    h - 2 * margin,
                    SRCCOPY,
                );
            } else {
                BitBlt(self.dc, x, y, w, h, src, 0, 0, SRCCOPY);
            }
            RestoreDC(self.dc, save);
            DeleteObject(clip);
            SelectObject(src, old);
            DeleteDC(src);
        }
    }
    pub fn stroke(&self, b: Box2, radius: i32, argb: u32, thickness: f32) {
        self.path(b, radius, argb, thickness)
    }
    pub fn round(&self, b: Box2, radius: i32, c: u32) {
        self.path(b, radius, c, 0.)
    }
    fn path(&self, b: Box2, radius: i32, c: u32, thickness: f32) {
        let r = self.rect(b);
        if unsafe { RectVisible(self.dc, &r) } == 0 {
            return;
        }
        let (x, y, w, h) = (r.left, r.top, r.right - r.left, r.bottom - r.top);
        if w <= 0 || h <= 0 {
            return;
        }
        let d = px(radius * 2, self.dpi).min(w).min(h).max(1);
        unsafe {
            let mut g = null_mut();
            let mut path = null_mut();
            GdipCreateFromHDC(self.dc, &mut g);
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipCreatePath(FillModeWinding, &mut path);
            for (a, b, angle) in [
                (x, y, 180.),
                (x + w - d, y, 270.),
                (x + w - d, y + h - d, 0.),
                (x, y + h - d, 90.),
            ] {
                GdipAddPathArcI(path, a, b, d, d, angle, 90.);
            }
            GdipClosePathFigure(path);
            if thickness > 0. {
                let mut pen = null_mut();
                GdipCreatePen1(c, thickness, UnitPixel, &mut pen);
                GdipDrawPath(g, pen, path);
                GdipDeletePen(pen);
            } else {
                let mut brush = null_mut();
                GdipCreateSolidFill(0xff000000 | c, &mut brush);
                GdipFillPath(g, brush.cast(), path);
                GdipDeleteBrush(brush.cast());
            }
            GdipDeletePath(path);
            GdipDeleteGraphics(g);
        }
    }

    pub fn clock(&self, b: Box2, seconds: u64, size: i32, color: u32) {
        if unsafe { RectVisible(self.dc, &self.rect(b)) } == 0 {
            return;
        }
        let s = crate::ui::time(seconds);
        let height = px(size, self.dpi);
        unsafe {
            let old = SelectObject(self.dc, self.res.font(height, 500, false));
            let mut digits = self.res.digits.borrow_mut();
            let face = digits
                .entry(height)
                .or_insert_with(|| crate::typeface::Numerals::new(self.dc));
            if let Some(numbers) = face {
                SetBkMode(self.dc, TRANSPARENT as _);
                SetTextColor(self.dc, rgb(color));
                let r = self.rect(b);
                let mut metrics = TEXTMETRICW::default();
                GetTextMetricsW(self.dc, &mut metrics);
                numbers.draw(
                    self.dc,
                    &s,
                    r.left,
                    (r.top + r.bottom - metrics.tmHeight) / 2,
                );
            } else {
                self.label(b, &s, size, 500, color)
            }
            SelectObject(self.dc, old);
        }
    }
    pub fn measure(&self, text: &str, size: i32, weight: i32) -> i32 {
        unsafe {
            let old = SelectObject(self.dc, self.res.font(px(size, self.dpi), weight, false));
            let mut extent = windows_sys::Win32::Foundation::SIZE::default();
            let chars = wide(text);
            GetTextExtentPoint32W(self.dc, chars.as_ptr(), (chars.len() - 1) as _, &mut extent);
            SelectObject(self.dc, old);
            logical(extent.cx, self.dpi) + 1
        }
    }
    pub fn label(&self, b: Box2, s: &str, size: i32, weight: i32, c: u32) {
        self.text(b, s, size, weight, c, false)
    }
    pub fn icon(&self, b: Box2, code: u32, size: i32, c: u32) {
        self.text(
            b,
            &char::from_u32(code).unwrap().to_string(),
            size,
            400,
            c,
            true,
        )
    }
    fn text(&self, b: Box2, s: &str, size: i32, weight: i32, c: u32, icon: bool) {
        if b[2] <= 0 || unsafe { RectVisible(self.dc, &self.rect(b)) } == 0 {
            return;
        }
        unsafe {
            let previous = SelectObject(self.dc, self.res.font(px(size, self.dpi), weight, icon));
            SetBkMode(self.dc, TRANSPARENT as _);
            SetTextColor(self.dc, rgb(c));
            let mut r = self.rect(b);
            let flags = DT_SINGLELINE
                | DT_VCENTER
                | DT_NOPREFIX
                | if icon { DT_CENTER } else { DT_END_ELLIPSIS };
            if !icon && weight >= 650 && s.is_ascii() && self.measure(s, size, weight) <= b[2] {
                let chars = wide(s);
                let em = px(size, self.dpi);
                let mut advance = vec![0i32; s.len()];
                let mut line = windows_sys::Win32::Foundation::SIZE::default();
                GetTextExtentExPointW(
                    self.dc,
                    chars.as_ptr(),
                    s.len() as _,
                    i32::MAX,
                    null_mut(),
                    advance.as_mut_ptr(),
                    &mut line,
                );
                // Convert cumulative widths to per-glyph advances with -0.02 em tracking.
                let mut last = 0;
                for (index, width) in advance.iter_mut().enumerate() {
                    let edge = *width - (((index as i32 + 1) * em + 25) / 50);
                    *width = edge - last;
                    last = edge;
                }
                ExtTextOutW(
                    self.dc,
                    r.left,
                    (r.top + r.bottom - line.cy) / 2,
                    ETO_CLIPPED,
                    &r,
                    chars.as_ptr(),
                    s.len() as _,
                    advance.as_ptr(),
                );
            } else {
                DrawTextW(self.dc, wide(s).as_ptr(), -1, &mut r, flags);
            }
            SelectObject(self.dc, previous);
        }
    }
}
