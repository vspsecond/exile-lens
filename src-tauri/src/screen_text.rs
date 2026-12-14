//! Reads the text on the game window for an `ocr-text` hotkey (PoE 2: the
//! Expedition Runeshape Tome, priced by the UI).
//!
//! On the key press only: one picture of the game window's client area
//! (GDI copy of what is on screen), read by Windows' own text recognition
//! (`Windows.Media.Ocr`) on this PC. The picture is dropped right after;
//! the text goes only to the app's own UI, never to a log, a file or the
//! network. Upstream reads Heist gems the same way with Tesseract
//! (`main/src/vision`), which needs files the player downloads by hand.

use crate::types::Rect;
use serde::Serialize;

/// One line of recognized text, in pixels of the captured window.
#[derive(Clone, Serialize)]
pub struct TextLine {
    pub text: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

pub struct ScreenText {
    pub lines: Vec<TextLine>,
    pub width: i32,
    pub height: i32,
    /// Read a second time, with the game's cursor painted over.
    pub reread: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
    /// Windows has no text recognition for the game's language.
    NoLanguage,
    /// The game window could not be copied.
    Capture,
    /// Text recognition failed.
    Recognize,
}

impl ReadError {
    /// The code the UI shows a message for.
    pub fn code(self) -> &'static str {
        match self {
            ReadError::NoLanguage => "no-language",
            ReadError::Capture => "capture",
            ReadError::Recognize => "recognize",
        }
    }
}

/// Windows OCR language tags (BCP-47 prefixes) for the UI's game language.
pub fn ocr_language_prefixes(lang: &str) -> &'static [&'static str] {
    match lang {
        "ru" => &["ru"],
        "cmn-Hant" => &["zh-Hant", "zh-TW", "zh-HK"],
        "ko" => &["ko"],
        "ja" => &["ja"],
        "de" => &["de"],
        "es" => &["es"],
        "pt" => &["pt"],
        "fr" => &["fr"],
        "th" => &["th"],
        _ => &["en"],
    }
}

/// The installed OCR language to read the game's language with.
pub fn pick_language(installed: &[String], lang: &str) -> Option<String> {
    ocr_language_prefixes(lang).iter().find_map(|prefix| {
        let prefix = prefix.to_ascii_lowercase();
        installed
            .iter()
            .find(|tag| {
                let tag = tag.to_ascii_lowercase();
                tag == prefix || tag.starts_with(&format!("{prefix}-"))
            })
            .cloned()
    })
}

/// The radius of the disc the game draws as its cursor, as a share of the
/// window's height (40 px at 1440p, plus its rim).
const CURSOR_RADIUS: f32 = 0.032;

/// The cursor over the page can make Windows read the whole picture askew,
/// every line garbled: a text angle above this (degrees) means it did.
const MAX_TEXT_ANGLE: f64 = 1.0;

/// The cursor's radius in a picture of a window `height` pixels high.
pub fn cursor_radius(height: i32) -> i32 {
    (height as f32 * CURSOR_RADIUS).round() as i32
}

/// Paints the game's cursor over (a disc of `radius` around `center`, in
/// BGRA rows of `width`) with the colour of the ring just outside it.
pub fn paint_over_cursor(
    pixels: &mut [u8],
    width: i32,
    height: i32,
    center: (i32, i32),
    radius: i32,
) {
    let (cx, cy) = center;
    let pixel = |x: i32, y: i32| (y as usize * width as usize + x as usize) * 4;
    let around = |r: i32| {
        let xs = (cx - r).max(0)..=(cx + r).min(width - 1);
        let ys = (cy - r).max(0)..=(cy + r).min(height - 1);
        ys.flat_map(move |y| xs.clone().map(move |x| (x, y)))
            .map(move |(x, y)| (x, y, (x - cx).pow(2) + (y - cy).pow(2)))
    };
    let ring = (radius + 2).pow(2)..=(radius + 6).pow(2);
    let mut sum = [0u64; 3];
    let mut count = 0u64;
    for (x, y, d) in around(radius + 6) {
        if ring.contains(&d) {
            let i = pixel(x, y);
            for (c, total) in sum.iter_mut().enumerate() {
                *total += u64::from(pixels[i + c]);
            }
            count += 1;
        }
    }
    if count == 0 {
        return;
    }
    let fill = sum.map(|total| (total / count) as u8);
    for (x, y, d) in around(radius) {
        if d <= radius * radius {
            let i = pixel(x, y);
            pixels[i..i + 3].copy_from_slice(&fill);
        }
    }
}

/// Integer factor that brings the larger side under `max_dim`.
pub fn downscale_factor(width: i32, height: i32, max_dim: i32) -> i32 {
    let side = width.max(height);
    if max_dim <= 0 || side <= max_dim {
        1
    } else {
        (side + max_dim - 1) / max_dim
    }
}

/// Copy the game window's client area and read its text. `exclude`: our
/// overlay window, kept out of the picture while it stays on screen;
/// `cursor`: where the mouse is, in pixels of the picture.
pub fn read(
    bounds: Rect,
    lang: &str,
    exclude: Option<isize>,
    cursor: (i32, i32),
) -> Result<ScreenText, ReadError> {
    #[cfg(windows)]
    {
        let pixels = {
            let _hidden = exclude.and_then(win::HiddenFromCapture::new);
            win::capture(bounds)
        }
        .ok_or(ReadError::Capture)?;
        win::recognize(pixels, bounds.width, bounds.height, lang, cursor)
    }
    #[cfg(not(windows))]
    {
        let _ = (bounds, lang, exclude, cursor);
        Err(ReadError::Capture)
    }
}

#[cfg(windows)]
mod win {
    use super::{ReadError, ScreenText, TextLine};
    use crate::types::Rect;
    use std::ffi::c_void;
    use windows::core::HSTRING;
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::DwmFlush;
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
        SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    };

    /// Windows 10 2004, the first with `WDA_EXCLUDEFROMCAPTURE`: older ones
    /// black the window out instead, which would hide the game behind it.
    const EXCLUDE_FROM_CAPTURE_BUILD: u32 = 19041;

    /// Keeps a window of ours out of screen copies while it stays on screen
    /// (the overlay: price tags next to the rows would be read with them).
    pub(super) struct HiddenFromCapture(HWND);

    impl HiddenFromCapture {
        pub(super) fn new(hwnd: isize) -> Option<Self> {
            if hwnd == 0 || windows_version::OsVersion::current().build < EXCLUDE_FROM_CAPTURE_BUILD
            {
                return None;
            }
            let hwnd = HWND(hwnd as *mut c_void);
            unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) }.ok()?;
            // applies from the next frame DWM composes
            let _ = unsafe { DwmFlush() };
            Some(Self(hwnd))
        }
    }

    impl Drop for HiddenFromCapture {
        fn drop(&mut self) {
            let _ = unsafe { SetWindowDisplayAffinity(self.0, WDA_NONE) };
        }
    }

    /// BGRA pixels (top-down rows) of a screen rectangle.
    pub(super) fn capture(b: Rect) -> Option<Vec<u8>> {
        if b.width <= 0 || b.height <= 0 {
            return None;
        }
        unsafe {
            let screen = GetDC(None);
            if screen.is_invalid() {
                return None;
            }
            let mem = CreateCompatibleDC(Some(screen));
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: b.width,
                    biHeight: -b.height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let mut out = None;
            if let Ok(dib) = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            {
                let old = SelectObject(mem, dib.into());
                if BitBlt(
                    mem,
                    0,
                    0,
                    b.width,
                    b.height,
                    Some(screen),
                    b.x,
                    b.y,
                    SRCCOPY,
                )
                .is_ok()
                    && !bits.is_null()
                {
                    let len = b.width as usize * b.height as usize * 4;
                    out = Some(std::slice::from_raw_parts(bits as *const u8, len).to_vec());
                }
                SelectObject(mem, old);
                let _ = DeleteObject(dib.into());
            }
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            out
        }
    }

    fn installed_languages() -> Vec<String> {
        let Ok(list) = OcrEngine::AvailableRecognizerLanguages() else {
            return Vec::new();
        };
        list.into_iter()
            .filter_map(|lang| lang.LanguageTag().ok())
            .map(|tag| tag.to_string())
            .collect()
    }

    /// Halve (or more) a BGRA image by averaging `factor`x`factor` blocks.
    fn shrink(pixels: &[u8], width: i32, height: i32, factor: i32) -> (Vec<u8>, i32, i32) {
        let (w, h, f) = (width as usize, height as usize, factor as usize);
        let (nw, nh) = (w / f, h / f);
        let mut out = vec![0u8; nw * nh * 4];
        for y in 0..nh {
            for x in 0..nw {
                let mut sum = [0u32; 3];
                for dy in 0..f {
                    let row = (y * f + dy) * w;
                    for dx in 0..f {
                        let i = (row + x * f + dx) * 4;
                        sum[0] += pixels[i] as u32;
                        sum[1] += pixels[i + 1] as u32;
                        sum[2] += pixels[i + 2] as u32;
                    }
                }
                let n = (f * f) as u32;
                let o = (y * nw + x) * 4;
                out[o] = (sum[0] / n) as u8;
                out[o + 1] = (sum[1] / n) as u8;
                out[o + 2] = (sum[2] / n) as u8;
                out[o + 3] = 255;
            }
        }
        (out, nw as i32, nh as i32)
    }

    pub(super) fn recognize(
        mut pixels: Vec<u8>,
        width: i32,
        height: i32,
        lang: &str,
        cursor: (i32, i32),
    ) -> Result<ScreenText, ReadError> {
        let tag =
            super::pick_language(&installed_languages(), lang).ok_or(ReadError::NoLanguage)?;
        let fail = |_| ReadError::Recognize;
        let language = Language::CreateLanguage(&HSTRING::from(tag)).map_err(fail)?;
        let engine = OcrEngine::TryCreateFromLanguage(&language).map_err(fail)?;

        let (lines, angle) = read_lines(&engine, &pixels, width, height)?;
        // read askew because of the cursor: again without it
        let (x, y) = cursor;
        let askew = angle.is_some_and(|angle| angle.abs() > super::MAX_TEXT_ANGLE);
        if askew && (0..width).contains(&x) && (0..height).contains(&y) {
            let radius = super::cursor_radius(height);
            super::paint_over_cursor(&mut pixels, width, height, cursor, radius);
            if let Ok((lines, _)) = read_lines(&engine, &pixels, width, height) {
                return Ok(ScreenText {
                    lines,
                    width,
                    height,
                    reread: true,
                });
            }
        }
        Ok(ScreenText {
            lines,
            width,
            height,
            reread: false,
        })
    }

    /// The lines Windows reads in a picture, and the angle it read them at.
    fn read_lines(
        engine: &OcrEngine,
        pixels: &[u8],
        width: i32,
        height: i32,
    ) -> Result<(Vec<TextLine>, Option<f64>), ReadError> {
        let fail = |_| ReadError::Recognize;
        let max_dim = OcrEngine::MaxImageDimension().unwrap_or(2600) as i32;
        let factor = super::downscale_factor(width, height, max_dim);
        let shrunk;
        let (pixels, w, h) = if factor > 1 {
            shrunk = shrink(pixels, width, height, factor);
            (&shrunk.0[..], shrunk.1, shrunk.2)
        } else {
            (pixels, width, height)
        };

        let writer = DataWriter::new().map_err(fail)?;
        writer.WriteBytes(pixels).map_err(fail)?;
        let buffer = writer.DetachBuffer().map_err(fail)?;
        let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
            &buffer,
            BitmapPixelFormat::Bgra8,
            w,
            h,
            BitmapAlphaMode::Ignore,
        )
        .map_err(fail)?;
        let result = engine
            .RecognizeAsync(&bitmap)
            .and_then(|op| op.join())
            .map_err(fail)?;
        let angle = result.TextAngle().and_then(|angle| angle.Value()).ok();

        let mut lines = Vec::new();
        for line in result.Lines().map_err(fail)? {
            let Ok(text) = line.Text() else { continue };
            let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            if let Ok(words) = line.Words() {
                for word in words {
                    if let Ok(r) = word.BoundingRect() {
                        x0 = x0.min(r.X);
                        y0 = y0.min(r.Y);
                        x1 = x1.max(r.X + r.Width);
                        y1 = y1.max(r.Y + r.Height);
                    }
                }
            }
            if x0 > x1 {
                continue;
            }
            let scale = factor as f32;
            lines.push(TextLine {
                text: text.to_string(),
                x: (x0 * scale).round() as i32,
                y: (y0 * scale).round() as i32,
                width: ((x1 - x0) * scale).round() as i32,
                height: ((y1 - y0) * scale).round() as i32,
            });
        }
        Ok((lines, angle))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_installed_language_of_the_game() {
        let installed = vec![
            "en-US".to_string(),
            "ru".to_string(),
            "zh-Hant-TW".to_string(),
        ];
        assert_eq!(pick_language(&installed, "en").as_deref(), Some("en-US"));
        assert_eq!(pick_language(&installed, "ru").as_deref(), Some("ru"));
        assert_eq!(
            pick_language(&installed, "cmn-Hant").as_deref(),
            Some("zh-Hant-TW")
        );
        // never another language's reader: its text would be garbage
        assert_eq!(pick_language(&installed, "de"), None);
        assert_eq!(pick_language(&["english".to_string()], "en"), None);
    }

    #[test]
    fn paints_the_cursor_over_with_the_colour_around_it() {
        let (width, height) = (40, 30);
        let mut pixels = [10u8, 20, 30, 255].repeat(width * height);
        let at = |x: usize, y: usize| (y * width + x) * 4;
        // a white disc in the corner, partly off the picture
        for y in 0..6 {
            for x in 0..6 {
                pixels[at(x, y)..at(x, y) + 3].copy_from_slice(&[255; 3]);
            }
        }
        paint_over_cursor(&mut pixels, width as i32, height as i32, (1, 1), 6);
        assert_eq!(pixels[at(0, 0)..at(0, 0) + 4], [10, 20, 30, 255]);
        assert_eq!(pixels[at(5, 3)..at(5, 3) + 4], [10, 20, 30, 255]);
        // the cursor near the far corner: nothing to read outside the picture
        paint_over_cursor(&mut pixels, width as i32, height as i32, (39, 29), 50);
        assert_eq!(cursor_radius(1440), 46);
    }
}
