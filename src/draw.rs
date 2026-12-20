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
    fonts: RefCell<HashMap<(i32, i32, bool), HFONT>>,
    photos: RefCell<HashMap<(usize, i32, i32), Photo>>,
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
        self.photos.borrow_mut().clear()
    }
    pub fn font(&self, height: i32, weight: i32, icon: bool) -> HFONT {
        *self
            .fonts
            .borrow_mut()
            .entry((height, weight, icon))
            .or_insert_with(|| unsafe {
                let name = if icon {
                    "Segoe Fluent Icons"
                } else {
                    "Segoe UI"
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
            let photo = cache.entry((i, w, h)).or_insert_with(|| {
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
            BitBlt(self.dc, x, y, w, h, src, 0, 0, SRCCOPY);
            RestoreDC(self.dc, save);
            DeleteObject(clip);
            SelectObject(src, old);
            DeleteDC(src);
        }
    }
    pub fn round(&self, b: Box2, radius: i32, c: u32) {
        let r = self.rect(b);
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
            {
                let mut brush = null_mut();
                GdipCreateSolidFill(0xff000000 | c, &mut brush);
                GdipFillPath(g, brush.cast(), path);
                GdipDeleteBrush(brush.cast());
            }
            GdipDeletePath(path);
            GdipDeleteGraphics(g);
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
        if b[2] <= 0 {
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
            DrawTextW(self.dc, wide(s).as_ptr(), -1, &mut r, flags);
            SelectObject(self.dc, previous);
        }
    }
}
