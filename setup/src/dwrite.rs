//! Text drawn by DirectWrite, for the setup and (by path) the app. GDI puts
//! every letter on a whole pixel, which leaves uneven gaps between them at
//! ordinary sizes; DirectWrite places them where the font says and smooths
//! their curves both ways, like the rest of Windows 11. It draws nothing on a
//! window: `Pen::line` gives back how much of each pixel a line of text covers.
//! Where it can't, callers fall back to GDI.

/// `raw` (0 to 255: how much of the pixel, or of one of its colours, the text
/// covers) made ready for a plain blend, for text of brightness `light` (0
/// black, 1 white). DirectWrite's own correction: more contrast, and a gamma of
/// 1.8, so dark text on light looks as heavy as light text on dark.
pub fn shade(raw: u8, light: f32, contrast: f32) -> u8 {
    let a = raw as f32 / 255.0;
    // Light text needs less extra contrast than dark text.
    let k = contrast * (3.0 - 4.0 * light).clamp(0.0, 1.0);
    let a = a * (k + 1.0) / (a * k + 1.0);
    let (g0, g1, g2, g3) = (0.1469 / 4.0, -0.8911 / 4.0, 1.4644 / 4.0, -0.3234 / 4.0);
    let a = a + a * (1.0 - a) * ((g0 * light + g1) * a + (g2 * light + g3));
    (a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// How bright a colour (0 to 1 each) looks, 0 to 1.
pub fn light(c: [f32; 3]) -> f32 {
    0.30 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

#[cfg(windows)]
pub use pen::{cleartype_on, Line, Pen};

#[cfg(windows)]
mod pen {
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::sync::{Arc, Mutex};
    use windows::core::{implement, Ref, Result, BOOL, HSTRING, IUnknown};
    use windows::Win32::Graphics::DirectWrite::*;

    /// Whether Windows smooths text with ClearType (the default).
    pub fn cleartype_on() -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        unsafe {
            let mut on: i32 = 0;
            let mut kind: u32 = 0;
            SystemParametersInfoW(SPI_GETFONTSMOOTHING, 0, &mut on as *mut i32 as *mut _, 0) != 0
                && on != 0
                && SystemParametersInfoW(SPI_GETFONTSMOOTHINGTYPE, 0, &mut kind as *mut u32 as *mut _, 0) != 0
                && kind == FE_FONTSMOOTHINGCLEARTYPE
        }
    }

    /// A line of text: per pixel, how much it covers of the red, the green and
    /// the blue (rows top to bottom, before `shade`). The text starts one pixel in.
    #[derive(Default)]
    pub struct Line {
        pub w: usize,
        pub h: usize,
        pub px: Vec<[u8; 3]>,
    }

    pub struct Pen {
        factory: IDWriteFactory,
        fonts: IDWriteFontCollection,
        /// By size, weight and face; None: Windows doesn't have it.
        formats: HashMap<(u32, u16, &'static str), Option<IDWriteTextFormat>>,
        /// The extra contrast the user chose in the ClearType tuner.
        pub contrast: f32,
        /// The screen's colours go blue, green, red.
        bgr: bool,
        /// The same coverage for the three colours: no ClearType.
        grey: bool,
    }

    impl Pen {
        /// `colour`: ClearType, for text on an opaque background.
        pub fn new(colour: bool) -> Option<Pen> {
            unsafe {
                let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()?;
                let mut fonts = None;
                factory.GetSystemFontCollection(&mut fonts, false).ok()?;
                let params = factory.CreateRenderingParams().ok()?;
                let order = params.GetPixelGeometry();
                Some(Pen {
                    fonts: fonts?,
                    formats: HashMap::new(),
                    contrast: params.GetEnhancedContrast().clamp(0.0, 2.0),
                    bgr: order == DWRITE_PIXEL_GEOMETRY_BGR,
                    grey: !colour || order == DWRITE_PIXEL_GEOMETRY_FLAT,
                    factory,
                })
            }
        }

        fn format(&mut self, faces: &[&'static str], px: u32, weight: u16) -> Option<IDWriteTextFormat> {
            faces.iter().find_map(|face| {
                let (factory, fonts) = (&self.factory, &self.fonts);
                let made = self.formats.entry((px, weight, face)).or_insert_with(|| unsafe {
                    let name = HSTRING::from(*face);
                    let (mut index, mut exists) = (0, BOOL(0));
                    fonts.FindFamilyName(&name, &mut index, &mut exists).ok()?;
                    if !exists.as_bool() {
                        return None;
                    }
                    let weight = DWRITE_FONT_WEIGHT(weight as i32);
                    // The locale picks the font for what Segoe UI doesn't have: with
                    // "en-us", Chinese could come out in a Japanese font.
                    let f = factory
                        .CreateTextFormat(&name, fonts, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, px as f32, &HSTRING::from("zh-cn"))
                        .ok()?;
                    f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP).ok()?;
                    Some(f)
                });
                made.clone()
            })
        }

        /// `s` on one line, `px` pixels font size, in the first of `faces` that
        /// Windows has. As tall as the line.
        pub fn line(&mut self, s: &str, faces: &[&'static str], px: u32, weight: u16) -> Option<Line> {
            let format = self.format(faces, px, weight)?;
            let text: Vec<u16> = s.encode_utf16().collect();
            unsafe {
                let layout = self.factory.CreateTextLayout(&text, &format, 100_000.0, 1000.0).ok()?;
                let mut size = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut size).ok()?;
                let (mut lines, mut n) = ([DWRITE_LINE_METRICS::default()], 0);
                layout.GetLineMetrics(Some(&mut lines), &mut n).ok()?;
                // A pixel on each side for anti-aliasing and overhangs.
                let w = size.widthIncludingTrailingWhitespace.ceil().max(0.0) as usize + 2;
                let h = (size.height.round() as usize).max(1);
                let page = Arc::new(Mutex::new(Line { w, h, px: vec![[0; 3]; w * h] }));
                let to: IDWriteTextRenderer = Collect { page: page.clone(), factory: self.factory.clone(), base: lines[0].baseline.round() }.into();
                layout.Draw(None, &to, 1.0, 0.0).ok()?;
                drop(to);
                let mut line = std::mem::take(&mut *page.lock().ok()?);
                for p in &mut line.px {
                    if self.grey {
                        *p = [((p[0] as u16 + p[1] as u16 + p[2] as u16 + 1) / 3) as u8; 3];
                    } else if self.bgr {
                        p.reverse();
                    }
                }
                Some(line)
            }
        }
    }

    /// Takes the letters DirectWrite has laid out and gathers their coverage.
    #[implement(IDWriteTextRenderer)]
    struct Collect {
        page: Arc<Mutex<Line>>,
        factory: IDWriteFactory,
        /// The baseline, on a whole pixel so every line is equally sharp.
        base: f32,
    }

    impl IDWritePixelSnapping_Impl for Collect_Impl {
        fn IsPixelSnappingDisabled(&self, _: *const c_void) -> Result<BOOL> {
            Ok(true.into())
        }

        fn GetCurrentTransform(&self, _: *const c_void, to: *mut DWRITE_MATRIX) -> Result<()> {
            unsafe { *to = DWRITE_MATRIX { m11: 1.0, m22: 1.0, ..Default::default() } };
            Ok(())
        }

        fn GetPixelsPerDip(&self, _: *const c_void) -> Result<f32> {
            Ok(1.0)
        }
    }

    impl IDWriteTextRenderer_Impl for Collect_Impl {
        fn DrawGlyphRun(
            &self,
            _: *const c_void,
            x: f32,
            _y: f32,
            _: DWRITE_MEASURING_MODE,
            run: *const DWRITE_GLYPH_RUN,
            _: *const DWRITE_GLYPH_RUN_DESCRIPTION,
            _: Ref<IUnknown>,
        ) -> Result<()> {
            unsafe {
                let drawn = self.factory.CreateGlyphRunAnalysis(
                    run,
                    1.0,
                    None,
                    DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
                    DWRITE_MEASURING_MODE_NATURAL,
                    x,
                    self.base,
                )?;
                let b = drawn.GetAlphaTextureBounds(DWRITE_TEXTURE_CLEARTYPE_3x1)?;
                let (w, h) = ((b.right - b.left).max(0) as usize, (b.bottom - b.top).max(0) as usize);
                if w == 0 || h == 0 {
                    return Ok(()); // spaces
                }
                let mut a = vec![0u8; w * h * 3];
                drawn.CreateAlphaTexture(DWRITE_TEXTURE_CLEARTYPE_3x1, &b, &mut a)?;
                let Ok(mut page) = self.page.lock() else { return Ok(()) };
                let (pw, ph) = (page.w as i32, page.h as i32);
                for (i, c) in a.chunks_exact(3).enumerate() {
                    let (px, py) = (b.left + (i % w) as i32, b.top + (i / w) as i32);
                    if (0..pw).contains(&px) && (0..ph).contains(&py) {
                        let p = &mut page.px[(py * pw + px) as usize];
                        *p = [p[0].max(c[0]), p[1].max(c[1]), p[2].max(c[2])];
                    }
                }
                Ok(())
            }
        }

        fn DrawUnderline(&self, _: *const c_void, _: f32, _: f32, _: *const DWRITE_UNDERLINE, _: Ref<IUnknown>) -> Result<()> {
            Ok(())
        }

        fn DrawStrikethrough(&self, _: *const c_void, _: f32, _: f32, _: *const DWRITE_STRIKETHROUGH, _: Ref<IUnknown>) -> Result<()> {
            Ok(())
        }

        fn DrawInlineObject(&self, _: *const c_void, _: f32, _: f32, _: Ref<IDWriteInlineObject>, _: BOOL, _: BOOL, _: Ref<IUnknown>) -> Result<()> {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shading_keeps_the_ends_and_evens_out_the_middle() {
        for l in [0.0, 0.5, 1.0] {
            assert_eq!((shade(0, l, 0.5), shade(255, l, 0.5)), (0, 255));
            let steps: Vec<u8> = (0..=255).map(|a| shade(a, l, 0.5)).collect();
            assert!(steps.windows(2).all(|w| w[0] <= w[1]), "never goes back");
        }
        assert!(shade(128, 1.0, 0.5) > 128, "white text is not thinned");
        assert!(shade(128, 0.0, 0.5) > shade(128, 0.0, 0.0), "more contrast, heavier dark text");
        assert!((light([1.0; 3]) - 1.0).abs() < 1e-6);
    }
}
