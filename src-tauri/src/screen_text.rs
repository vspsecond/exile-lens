//! Reads the text on the game window for an `ocr-text` hotkey (PoE 2: the
//! Expedition Runeshape Tome, priced by the UI).
//!
//! On the key press only: one picture of the game window's client area
//! (GDI copy of what is on screen), read by Windows' own text recognition
//! (`Windows.Media.Ocr`) on this PC, three ways at once: as it is, in
//! another tone and at another size. Windows reads each a bit differently
//! and now and then one askew or not at all; the UI takes the rows any of
//! them read. The picture is dropped right after; the text goes only to
//! the app's own UI, never to a log, a file or the network. Upstream reads
//! Heist gems the same way with Tesseract (`main/src/vision`), which needs
//! files the player downloads by hand.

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
    /// The picture as it was copied, read.
    pub lines: Vec<TextLine>,
    /// The same picture read again, changed a little: the game's cursor
    /// painted over, another tone, another size.
    pub other_reads: Vec<Vec<TextLine>>,
    pub width: i32,
    pub height: i32,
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

/// A word's box in a picture Windows read, in its pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WordBox {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The share of a word's slant that Windows adds to its height when it reads
/// a straight picture askew (measured on Runeshape Tome pages).
const SLANT: f32 = 0.65;

/// Windows may take a straight picture for turned (`angle` degrees,
/// clockwise) and read it so: it gives each word where it stands in the
/// picture turned straight, as tall as its slant there. The word back where
/// it is in the picture, turned around the picture's `center`.
pub fn unturn(word: WordBox, angle: f64, center: (f32, f32)) -> WordBox {
    if angle == 0.0 {
        return word;
    }
    let (sin, cos) = (angle as f32).to_radians().sin_cos();
    let mx = word.x + word.width / 2.0 - center.0;
    let my = word.y + word.height / 2.0 - center.1;
    let x = center.0 + mx * cos - my * sin;
    let y = center.1 + mx * sin + my * cos;
    let height = (word.height - SLANT * word.width * sin.abs()).max(word.height / 2.0);
    WordBox {
        x: x - word.width / 2.0,
        y: y - height / 2.0,
        width: word.width,
        height,
    }
}

/// The other tone a picture is read in: lighter middle tones, more contrast.
const TONE_GAMMA: f32 = 0.8;
const TONE_CONTRAST: f32 = 1.2;

/// The picture (BGRA) in the other tone.
pub fn tone(pixels: &mut [u8]) {
    let curve: [u8; 256] = std::array::from_fn(|v| {
        let t = 255.0 * (v as f32 / 255.0).powf(TONE_GAMMA);
        ((t - 128.0) * TONE_CONTRAST + 128.0)
            .round()
            .clamp(0.0, 255.0) as u8
    });
    for pixel in pixels.as_chunks_mut::<4>().0 {
        for c in &mut pixel[..3] {
            *c = curve[*c as usize];
        }
    }
}

const LARGER: f32 = 1.25;
const SMALLER: f32 = 0.9;
/// The size of a last read when the others found no text at all.
const LAST: f32 = 0.8;

/// The other size a picture is read at: larger, or smaller when the text is
/// large already (above 1440p) or Windows reads no larger pictures.
pub fn other_size(width: i32, height: i32, max_dim: i32) -> f32 {
    let side = width.max(height) as f32 * LARGER;
    if height <= 1440 && side <= max_dim as f32 {
        LARGER
    } else {
        SMALLER
    }
}

/// The picture (BGRA rows of `width`) `scale` times as large, bilinear.
pub fn resize(pixels: &[u8], width: i32, height: i32, scale: f32) -> (Vec<u8>, i32, i32) {
    let (w, h) = (width.max(1) as usize, height.max(1) as usize);
    let nw = ((w as f32 * scale).round() as usize).max(1);
    let nh = ((h as f32 * scale).round() as usize).max(1);
    // for each new pixel along a side: the two old ones and the second's weight
    let along = |n: usize, len: usize| -> Vec<(usize, usize, f32)> {
        (0..n)
            .map(|i| {
                let at = ((i as f32 + 0.5) / scale - 0.5).clamp(0.0, (len - 1) as f32);
                let first = at as usize;
                (first, (first + 1).min(len - 1), at - first as f32)
            })
            .collect()
    };
    let (xs, ys) = (along(nw, w), along(nh, h));
    let mut out = vec![0u8; nw * nh * 4];
    for (y, &(y0, y1, fy)) in ys.iter().enumerate() {
        for (x, &(x0, x1, fx)) in xs.iter().enumerate() {
            let o = (y * nw + x) * 4;
            for c in 0..3 {
                let at = |px: usize, py: usize| f32::from(pixels[(py * w + px) * 4 + c]);
                let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
                let bottom = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
                out[o + c] = (top * (1.0 - fy) + bottom * fy).round() as u8;
            }
            out[o + 3] = 255;
        }
    }
    (out, nw as i32, nh as i32)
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
        pixels: Vec<u8>,
        width: i32,
        height: i32,
        lang: &str,
        cursor: (i32, i32),
    ) -> Result<ScreenText, ReadError> {
        let tag =
            super::pick_language(&installed_languages(), lang).ok_or(ReadError::NoLanguage)?;
        let max_dim = OcrEngine::MaxImageDimension().unwrap_or(2600) as i32;
        // the other reads leave out the game's cursor, which can make Windows
        // read the whole picture askew
        let mut changed = pixels.clone();
        let (x, y) = cursor;
        if (0..width).contains(&x) && (0..height).contains(&y) {
            let radius = super::cursor_radius(height);
            super::paint_over_cursor(&mut changed, width, height, cursor, radius);
        }
        let size = super::other_size(width, height, max_dim);
        let read = |pixels: &[u8], w: i32, h: i32, scale: f32| {
            read_lines(&tag, pixels, w, h, scale, max_dim)
        };
        // at once: each read keeps one core busy for about 0.1 s at 1440p
        let (first, toned, sized) = std::thread::scope(|scope| {
            let toned = scope.spawn(|| {
                let mut toned = changed.clone();
                super::tone(&mut toned);
                read(&toned, width, height, 1.0)
            });
            let sized = scope.spawn(|| {
                let (sized, w, h) = super::resize(&changed, width, height, size);
                read(&sized, w, h, size)
            });
            let first = read(&pixels, width, height, 1.0);
            (first, joined(toned), joined(sized))
        });
        let mut others = vec![toned, sized];
        // no text in any read: Windows found none where there was some; once
        // more, smaller
        let found = |read: &Result<Vec<TextLine>, ReadError>| {
            read.as_ref().is_ok_and(|lines| !lines.is_empty())
        };
        if !found(&first) && !others.iter().any(found) {
            let (last, w, h) = super::resize(&changed, width, height, super::LAST);
            others.push(read(&last, w, h, super::LAST));
        }
        if first.is_err() && others.iter().all(Result::is_err) {
            return Err(ReadError::Recognize);
        }
        Ok(ScreenText {
            lines: first.unwrap_or_default(),
            other_reads: others.into_iter().filter_map(Result::ok).collect(),
            width,
            height,
        })
    }

    fn joined<T>(
        read: std::thread::ScopedJoinHandle<'_, Result<T, ReadError>>,
    ) -> Result<T, ReadError> {
        read.join().unwrap_or(Err(ReadError::Recognize))
    }

    /// The lines Windows reads in a picture `scale` times the size of the
    /// copied window, in pixels of the window.
    fn read_lines(
        language: &str,
        pixels: &[u8],
        width: i32,
        height: i32,
        scale: f32,
        max_dim: i32,
    ) -> Result<Vec<TextLine>, ReadError> {
        let fail = |_| ReadError::Recognize;
        let language = Language::CreateLanguage(&HSTRING::from(language)).map_err(fail)?;
        let engine = OcrEngine::TryCreateFromLanguage(&language).map_err(fail)?;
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
        // read askew: each word back where it is
        let angle = result
            .TextAngle()
            .and_then(|angle| angle.Value())
            .unwrap_or(0.0);
        let center = (w as f32 / 2.0, h as f32 / 2.0);
        // back to the window's pixels: the shrink, then the picture's size
        let to_window = factor as f32 / scale;

        let mut lines = Vec::new();
        for line in result.Lines().map_err(fail)? {
            let Ok(text) = line.Text() else { continue };
            let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            if let Ok(words) = line.Words() {
                for word in words {
                    if let Ok(r) = word.BoundingRect() {
                        let word = super::WordBox {
                            x: r.X,
                            y: r.Y,
                            width: r.Width,
                            height: r.Height,
                        };
                        let b = super::unturn(word, angle, center);
                        x0 = x0.min(b.x);
                        y0 = y0.min(b.y);
                        x1 = x1.max(b.x + b.width);
                        y1 = y1.max(b.y + b.height);
                    }
                }
            }
            if x0 > x1 {
                continue;
            }
            lines.push(TextLine {
                text: text.to_string(),
                x: (x0 * to_window).round() as i32,
                y: (y0 * to_window).round() as i32,
                width: ((x1 - x0) * to_window).round() as i32,
                height: ((y1 - y0) * to_window).round() as i32,
            });
        }
        Ok(lines)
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

    #[test]
    fn puts_the_words_of_a_picture_read_askew_back_in_place() {
        // "Skill:" on a tome page, as Windows gave it in a 1861x1075 picture
        // it read turned 6.5 degrees, and where it is
        let read = WordBox {
            x: 267.0,
            y: 402.0,
            width: 52.0,
            height: 25.0,
        };
        let word = unturn(read, 6.5, (930.5, 537.5));
        let (x, y) = (word.x + word.width / 2.0, word.y + word.height / 2.0);
        assert!(
            (x - 310.5).abs() < 2.0 && (y - 343.0).abs() < 3.0,
            "{word:?}"
        );
        assert!((word.height - 20.0).abs() < 3.0, "{word:?}");
        // read straight: as given
        assert_eq!(unturn(read, 0.0, (930.5, 537.5)), read);
    }
}
