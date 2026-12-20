//! Register private faces only for Venava's lifetime. Uniscribe applies the
//! bundled font's OpenType tabular number substitutions for clocks.
use std::ptr::{null, null_mut};
use windows_sys::Win32::{Foundation::HANDLE, Globalization::*, Graphics::Gdi::*};

pub struct Fonts(Vec<HANDLE>);
impl Default for Fonts {
    fn default() -> Self {
        let fonts: [&[u8]; 3] = [
            include_bytes!("../assets/fonts/SpaceGrotesk-Bold.ttf"),
            include_bytes!("../assets/fonts/PlusJakartaSans-Regular.ttf"),
            include_bytes!("../assets/fonts/PlusJakartaSans-Medium.ttf"),
        ];
        Self(
            fonts
                .iter()
                .filter_map(|bytes| unsafe {
                    let mut count = 0;
                    let handle = AddFontMemResourceEx(
                        bytes.as_ptr().cast(),
                        bytes.len() as _,
                        null_mut(),
                        &raw mut count,
                    );
                    (!handle.is_null()).then_some(handle)
                })
                .collect(),
        )
    }
}
impl Drop for Fonts {
    fn drop(&mut self) {
        for &h in &self.0 {
            unsafe {
                RemoveFontMemResourceEx(h);
            }
        }
    }
}

pub struct Numerals {
    glyphs: [u16; 11],
    pub width: i32,
}
impl Numerals {
    pub fn new(dc: HDC) -> Option<Self> {
        let digits: Vec<_> = "0123456789:".encode_utf16().collect();
        let mut feature = OPENTYPE_FEATURE_RECORD {
            tagFeature: u32::from_le_bytes(*b"tnum"),
            lParameter: 1,
        };
        let properties = TEXTRANGE_PROPERTIES {
            potfRecords: &mut feature,
            cotfRecords: 1,
        };
        let mut glyphs = [0u16; 40];
        let mut n = 0;
        let mut cache = null_mut();
        let mut analysis = SCRIPT_ANALYSIS::default();
        let mut items = [SCRIPT_ITEM::default(); 8];
        let mut tags = [0; 8];
        let mut runs = 0;
        unsafe {
            if ScriptItemizeOpenType(
                digits.as_ptr(),
                11,
                7,
                null(),
                null(),
                items.as_mut_ptr(),
                tags.as_mut_ptr(),
                &mut runs,
            ) >= 0
            {
                analysis = items[0].a;
            }
            let result = ScriptShapeOpenType(
                dc,
                &mut cache,
                &mut analysis,
                u32::from_le_bytes(*b"latn"),
                0,
                &11,
                &(&raw const properties),
                1,
                digits.as_ptr(),
                11,
                40,
                [0; 11].as_mut_ptr(),
                [SCRIPT_CHARPROP::default(); 11].as_mut_ptr(),
                glyphs.as_mut_ptr(),
                [SCRIPT_GLYPHPROP::default(); 40].as_mut_ptr(),
                &mut n,
            );
            ScriptFreeCache(&mut cache);
            if result < 0 || n != 11 || glyphs[..11].contains(&0) {
                return None;
            }
            let mut widths = [0; 10];
            if GetCharWidthI(dc, 0, 10, glyphs.as_ptr(), widths.as_mut_ptr()) == 0 {
                return None;
            }
            Some(Self {
                glyphs: glyphs[..11].try_into().ok()?,
                width: *widths.iter().max()?,
            })
        }
    }
    pub fn draw(&self, dc: HDC, text: &str, x: i32, y: i32) {
        let mut glyphs = [0u16; 24];
        let mut offsets = [self.width; 24];
        let n = text.len().min(24);
        for (i, b) in text.bytes().take(n).enumerate() {
            if !matches!(b, b'0'..=b'9' | b':') {
                return;
            }
            glyphs[i] = self.glyphs[(b - b'0') as usize];
            if b == b':' {
                offsets[i] = (self.width + 1) / 2
            }
        }
        unsafe {
            ExtTextOutW(
                dc,
                x,
                y,
                ETO_GLYPH_INDEX,
                null(),
                glyphs.as_ptr(),
                n as _,
                offsets.as_ptr(),
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bundled_faces_and_tabular_digits() {
        let res = crate::draw::Resources::default();
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            for (w, expected) in [
                (400, "Plus Jakarta Sans"),
                (500, "Plus Jakarta Sans Medium"),
                (700, "Space Grotesk"),
            ] {
                let old = SelectObject(dc, res.font(18, w, false));
                let mut face = [0; 64];
                GetTextFaceW(dc, 64, face.as_mut_ptr());
                let name = String::from_utf16_lossy(&face);
                assert_eq!(name.trim_end_matches('\0'), expected);
                if w == 500 {
                    assert!(Numerals::new(dc).unwrap().width > 0)
                }
                SelectObject(dc, old);
            }
            DeleteDC(dc);
        }
    }
}
