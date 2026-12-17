//! CPU-only English OCR. Raw screenshots never leave memory; outputs use
//! original physical pixel coordinates and confidences in [0, 1].
mod native;

use native::{Handle, Native};
use seam_core::{Cancel, Frame, Word};
use sha2::{Digest, Sha256};
use std::{
    ffi::CStr,
    fmt,
    fs::File,
    io::Read,
    path::Path,
    ptr::null_mut,
    time::{Duration, Instant},
};

const HASH: &str = include_str!("../../../src-tauri/resources/ocr/eng.sha256");
const MODEL_BYTES: u64 = 4_113_088;
const MAX_WORDS: usize = 2_048;
const MAX_BYTES: usize = 65_536;
const WORD: i32 = 3; // TessPageIteratorLevel::RIL_WORD
const MAX_PIXELS: u64 = 33_554_432;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Runtime,
    Missing,
    Corrupt,
    Cancelled,
    InvalidFrame,
    TooMuchText,
    Recognition,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Runtime => {
                "Tesseract 5 runtime unavailable. Install the offline OCR prerequisite."
            }
            Self::Missing => "English OCR model missing. Repair Seam’s offline assets.",
            Self::Corrupt => "English OCR model failed verification. Repair Seam’s offline assets.",
            Self::Cancelled => "Recognition cancelled.",
            Self::InvalidFrame => "Invalid or oversized image. Choose a smaller window.",
            Self::TooMuchText => "Too much text. Choose a smaller window.",
            Self::Recognition => "Could not read screen. Retry with a smaller, clearer window.",
        })
    }
}
impl std::error::Error for Error {}

fn check(cancel: &Cancel) -> Result<(), Error> {
    if cancel.is_cancelled() {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

fn model(data_dir: &Path) -> Result<Vec<u8>, Error> {
    let file = File::open(data_dir.join("eng.traineddata")).map_err(|_| Error::Missing)?;
    let mut bytes = Vec::with_capacity(MODEL_BYTES as usize);
    file.take(MODEL_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::Corrupt)?;
    if bytes.len() as u64 != MODEL_BYTES || format!("{:x}", Sha256::digest(&bytes)) != HASH.trim() {
        return Err(Error::Corrupt);
    }
    Ok(bytes)
}

pub struct Ocr {
    api: &'static Native,
    handle: Handle,
    pub load_time: Duration,
}

// SAFETY: exclusive ownership of a non-thread-affine Tesseract handle.
// The only operation on it requires &mut self, and Ocr isn't Sync.
unsafe impl Send for Ocr {}

impl Drop for Ocr {
    fn drop(&mut self) {
        // SAFETY: unique handle created below, library still live.
        unsafe { (self.api.TessBaseAPIDelete)(self.handle) };
    }
}

// Monitor is synchronous: Tesseract never keeps this pointer past Recognize().
unsafe extern "C" fn cancelled(context: Handle, _: i32) -> bool {
    context.is_null() || unsafe { &*context.cast::<Cancel>() }.is_cancelled()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Polarity {
    Auto,
    Preserve,
    Invert,
}

impl Ocr {
    pub fn load(data_dir: &Path) -> Result<Self, Error> {
        let start = Instant::now();
        let bytes = model(data_dir)?;
        let api = native::runtime()?;
        // SAFETY: Init5 copies the verified bytes before returning. No disk search
        // for a dictionary, ambient tessdata fallback, or external model process.
        unsafe {
            let handle = (api.TessBaseAPICreate)();
            if handle.is_null() {
                return Err(Error::Runtime);
            }
            let mut engine = Self {
                api,
                handle,
                load_time: Duration::ZERO,
            };
            let ret = (engine.api.TessBaseAPIInit5)(
                handle,
                bytes.as_ptr().cast(),
                bytes.len() as i32,
                c"eng".as_ptr(),
                1, // OEM_LSTM_ONLY, no legacy/adaptive classifier
                null_mut(),
                0,
                null_mut(),
                null_mut(),
                0,
                1,
            );
            if ret != 0 {
                return Err(Error::Runtime);
            }
            (engine.api.TessBaseAPISetPageSegMode)(handle, 6); // PSM_SINGLE_BLOCK: retain row order
            engine.load_time = start.elapsed();
            Ok(engine)
        }
    }

    pub fn recognize(&mut self, frame: &Frame, cancel: &Cancel) -> Result<Vec<Word>, Error> {
        self.recognize_with(frame, cancel, Polarity::Auto)
    }

    pub fn recognize_with(
        &mut self,
        frame: &Frame,
        cancel: &Cancel,
        polarity: Polarity,
    ) -> Result<Vec<Word>, Error> {
        check(cancel)?;
        let Some(pixels) = Pixels::new(frame, cancel, polarity)? else {
            return Ok(Vec::new());
        };
        check(cancel)?;
        let api = self.api;
        // SAFETY: width == stride for this packed, 8-bit plane. Each allocation
        // has one release. Monitor only borrows cancel for the synchronous call.
        unsafe {
            let monitor = (api.TessMonitorCreate)();
            if monitor.is_null() {
                return Err(Error::Runtime);
            }
            (api.TessMonitorSetCancelFunc)(monitor, cancelled);
            (api.TessMonitorSetCancelThis)(monitor, (cancel as *const Cancel).cast_mut().cast());
            (api.TessMonitorSetDeadlineMSecs)(monitor, 5_000);
            (api.TessBaseAPISetImage)(
                self.handle,
                pixels.data.as_ptr(),
                pixels.width as i32,
                pixels.height as i32,
                1,
                pixels.width as i32,
            );
            (api.TessBaseAPISetSourceResolution)(self.handle, 192);
            let status = (api.TessBaseAPIRecognize)(self.handle, monitor);
            (api.TessMonitorDelete)(monitor);
            let result = if cancel.is_cancelled() {
                Err(Error::Cancelled)
            } else if status != 0 {
                Err(Error::Recognition)
            } else {
                self.words(frame, &pixels, cancel)
            };
            (api.TessBaseAPIClear)(self.handle);
            result
        }
    }

    fn words(&self, frame: &Frame, pixels: &Pixels, cancel: &Cancel) -> Result<Vec<Word>, Error> {
        let api = self.api;
        let mut words = Vec::new();
        let mut bytes = 0;
        // SAFETY: the result iterator owns the page iterator and is deleted
        // before Clear; each Word owns a copy of the corresponding C string.
        unsafe {
            let it = (api.TessBaseAPIGetIterator)(self.handle);
            if it.is_null() {
                return Ok(words);
            }
            let page = (api.TessResultIteratorGetPageIterator)(it);
            let result = loop {
                if cancel.is_cancelled() {
                    break Err(Error::Cancelled);
                }
                let (mut x, mut y, mut r, mut b) = (0, 0, 0, 0);
                if !page.is_null()
                    && (api.TessPageIteratorBoundingBox)(page, WORD, &mut x, &mut y, &mut r, &mut b)
                        != 0
                {
                    let raw = (api.TessResultIteratorGetUTF8Text)(it, WORD);
                    if !raw.is_null() {
                        let token = CStr::from_ptr(raw).to_str().map(|v| v.trim().to_owned());
                        (api.TessDeleteText)(raw);
                        let Ok(text) = token else {
                            break Err(Error::Recognition);
                        };
                        let confidence = (api.TessResultIteratorConfidence)(it, WORD) / 100.0;
                        let x = map(x, pixels.width, frame.width);
                        let y = map(y, pixels.height, pixels.source_height);
                        let w = map(r, pixels.width, frame.width).saturating_sub(x);
                        let h = map(b, pixels.height, pixels.source_height).saturating_sub(y);
                        if !text.is_empty() && w > 0 && h > 0 && confidence.is_finite() {
                            bytes += text.len();
                            if words.len() == MAX_WORDS || bytes > MAX_BYTES {
                                break Err(Error::TooMuchText);
                            }
                            words.push(Word {
                                text,
                                x,
                                y,
                                w,
                                h,
                                confidence: confidence.clamp(0., 1.),
                            });
                        }
                    }
                }
                if (api.TessResultIteratorNext)(it, WORD) == 0 {
                    break Ok(words);
                }
            };
            (api.TessResultIteratorDelete)(it);
            result
        }
    }
}

fn map(value: i32, from: u32, to: u32) -> u32 {
    ((value.clamp(0, from as i32) as u64 * to as u64 + from as u64 / 2) / from as u64) as u32
}

struct Pixels {
    source_height: u32,
    data: Vec<u8>,
    width: u32,
    height: u32,
}

impl Pixels {
    fn new(frame: &Frame, cancel: &Cancel, polarity: Polarity) -> Result<Option<Self>, Error> {
        let Frame {
            width: w,
            height: h,
            rgba,
            ..
        } = frame;
        let (w, h) = (*w, *h);
        let count = w as u64 * h as u64;
        if w < 8
            || h < 8
            || w > 16_384
            || h > 16_384
            || count > MAX_PIXELS
            || rgba.len() != count as usize * 4
        {
            return Err(Error::InvalidFrame);
        }
        let mut gray = Vec::with_capacity(count as usize);
        let (mut min, mut max, mut total) = (255u8, 0u8, 0u64);
        for row in rgba.chunks_exact(w as usize * 4) {
            check(cancel)?;
            for p in row.chunks_exact(4) {
                let luma = (77 * p[0] as u32 + 150 * p[1] as u32 + 29 * p[2] as u32) >> 8;
                let value = (255 - (255 - luma) * p[3] as u32 / 255) as u8;
                gray.push(value);
                min = min.min(value);
                max = max.max(value);
                total += value as u64;
            }
        }
        if max - min < 20 {
            return Ok(None);
        }
        // A maximized terminal can have hundreds of identical blank rows.
        // Keep padding below the last change and preserve the original origin.
        let mut visible_height = h;
        if count > 420_000 {
            let background = gray[gray.len() - 1];
            let stride = w as usize;
            for row in gray.rchunks_exact(stride) {
                check(cancel)?;
                if row.iter().any(|&p| p != background) {
                    break;
                }
                visible_height -= 1;
            }
            visible_height = (visible_height + 24).min(h);
            gray.truncate(visible_height as usize * stride);
        }
        // Normalize a dark terminal to positive polarity. Pixel values never leave the worker.
        let should_invert = match polarity {
            Polarity::Auto => total < 128 * count,
            Polarity::Preserve => false,
            Polarity::Invert => true,
        };
        if should_invert {
            for p in &mut gray {
                *p = 255 - *p;
            }
        }
        // Upscale small text, bound large displays to ~8 MP, leave native sizes
        // elsewhere. Inverse transforms use the actual output size (incl. odd widths).
        let h = visible_height;
        let (width, height, data) = if count <= 420_000 && w <= 4096 && h <= 4096 {
            let mut data = Vec::with_capacity(gray.len() * 4);
            for y in 0..h as usize {
                check(cancel)?;
                let stride = w as usize;
                let top = &gray[y * stride..(y + 1) * stride];
                let next = (y + 1).min(h as usize - 1);
                let bottom = &gray[next * stride..(next + 1) * stride];
                let mean = |a: u8, b: u8| ((a as u16 + b as u16) / 2) as u8;
                for blend in [false, true] {
                    let val = |i: usize| {
                        if blend {
                            mean(top[i], bottom[i])
                        } else {
                            top[i]
                        }
                    };
                    for x in 0..stride {
                        let v = val(x);
                        data.extend([v, mean(v, val((x + 1).min(stride - 1)))]);
                    }
                }
            }
            (w * 2, h * 2, data)
        } else if count > 8_388_608 {
            let mut data = Vec::with_capacity(gray.len() / 4);
            for row in gray.chunks_exact(w as usize * 2) {
                check(cancel)?;
                let (a, b) = row.split_at(w as usize);
                for (u, v) in a.chunks_exact(2).zip(b.chunks_exact(2)) {
                    data.push(((u[0] as u16 + u[1] as u16 + v[0] as u16 + v[1] as u16) / 4) as u8);
                }
            }
            (w / 2, h / 2, data)
        } else {
            (w, h, gray)
        };
        Ok(Some(Self {
            source_height: visible_height,
            data,
            width,
            height,
        }))
    }
}

/// Reread one bounded PowerShell command from a known editor gutter case.
/// The crop is local and temporary; only matching words may gain confidence.
pub fn reread_windows_vscode_git(
    engine: &mut Ocr,
    frame: &Frame,
    words: &[Word],
    cancel: &Cancel,
    vscode_owner: bool,
) -> Result<Option<Vec<Word>>, Error> {
    let Some(plan) =
        seam_core::tasks::vscode_git_reread(words, frame.width, frame.height, vscode_owner)
    else {
        return Ok(None);
    };
    let reread = recognize_terminal_row(engine, frame, plan.bounds, cancel, true)?;
    let fresh = recognize_terminal_row(engine, frame, plan.fresh_bounds, cancel, false)?;
    if let Some(reconciled) = plan.reconcile(words, &reread, &fresh) {
        return Ok(Some(reconciled));
    }
    let fresh = recognize_terminal_row(engine, frame, plan.fresh_bounds, cancel, true)?;
    if let Some(reconciled) = plan.reconcile(words, &reread, &fresh) {
        return Ok(Some(reconciled));
    }
    // A solid graphics cursor is sometimes OCR'd as a tall letter pair.
    // Prove a uniform high-contrast filled rectangle in the bounded trailing
    // area before cutting it out; then re-read the remaining prompt unchanged.
    let Some((search, prompt_height)) = plan.ambiguous_cursor_search(words) else {
        return Ok(None);
    };
    if solid_cursor_left(frame, search, prompt_height).is_none() {
        return Ok(None);
    }
    Ok(plan.reconcile_with_verified_cursor(words, &reread, &fresh, true))
}

fn solid_cursor_left(
    frame: &Frame,
    [left, top, width, height]: [u32; 4],
    prompt_height: u32,
) -> Option<u32> {
    if !(5..=42).contains(&width)
        || height > 51
        || left.checked_add(width)? > frame.width
        || top.checked_add(height)? > frame.height
    {
        return None;
    }
    let pixel = |x: u32, y: u32| {
        let i = ((y * frame.width + x) * 4) as usize;
        [frame.rgba[i], frame.rgba[i + 1], frame.rgba[i + 2]]
    };
    let bright = |[r, g, b]: [u8; 3]| {
        let min = r.min(g).min(b);
        min >= 130 && r.max(g).max(b) - min <= 28
    };
    let (mut x0, mut y0, mut x1, mut y1, mut count) = (u32::MAX, u32::MAX, 0, 0, 0);
    for y in top..top + height {
        for x in left..left + width {
            if bright(pixel(x, y)) {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
                count += 1;
            }
        }
    }
    let w = x1.checked_sub(x0)? + 1;
    let h = y1.checked_sub(y0)? + 1;
    if !(5..=prompt_height + 3).contains(&w)
        || !(prompt_height + 4..=prompt_height * 2 + 3).contains(&h)
        || count != w * h
        || x0 <= left
        || x1 + 1 >= left + width
        || y0 <= top
        || y1 + 1 >= top + height
    {
        return None;
    }
    let fill = pixel(x0, y0);
    for y in y0 - 1..=y1 + 1 {
        for x in x0 - 1..=x1 + 1 {
            let px = pixel(x, y);
            if x >= x0 && x <= x1 && y >= y0 && y <= y1 {
                if (0..3).any(|c| px[c].abs_diff(fill[c]) > 8) {
                    return None;
                }
            } else if (0..3).any(|c| u16::from(px[c]) + 55 > u16::from(fill[c])) {
                return None;
            }
        }
    }
    Some(x0)
}

fn recognize_terminal_row(
    engine: &mut Ocr,
    frame: &Frame,
    [left, top, width, height]: [u32; 4],
    cancel: &Cancel,
    upscale: bool,
) -> Result<Vec<Word>, Error> {
    check(cancel)?;
    if frame.rgba.len() as u64 != u64::from(frame.width) * u64::from(frame.height) * 4 {
        return Err(Error::InvalidFrame);
    }
    if !upscale {
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        let stride = (frame.width * 4) as usize;
        for y in top..top + height {
            check(cancel)?;
            let offset = (y as usize) * stride + (left * 4) as usize;
            rgba.extend_from_slice(&frame.rgba[offset..offset + (width * 4) as usize]);
        }
        let crop = Frame::new(width, height, rgba).map_err(|_| Error::InvalidFrame)?;
        return engine.recognize(&crop, cancel);
    }
    let mut rgba = Vec::with_capacity((width * height * 16) as usize);
    // 2x linear interpolation on just this row. Use neighboring pixels
    // inside the crop, without changing the original frame or its OCR.
    for y in 0..height * 2 {
        if y % 16 == 0 {
            check(cancel)?;
        }
        let row = y / 2;
        let row_next = (row + 1).min(height - 1);
        for x in 0..width * 2 {
            let col = x / 2;
            let col_next = (col + 1).min(width - 1);
            let at = |dy, dx| (((top + dy) * frame.width + left + dx) * 4) as usize;
            let (a, b, c, d) = (
                at(row, col),
                at(row, col_next),
                at(row_next, col),
                at(row_next, col_next),
            );
            for i in 0..4 {
                let v = match (x % 2, y % 2) {
                    (0, 0) => u16::from(frame.rgba[a + i]),
                    (1, 0) => (u16::from(frame.rgba[a + i]) + u16::from(frame.rgba[b + i])) / 2,
                    (0, 1) => (u16::from(frame.rgba[a + i]) + u16::from(frame.rgba[c + i])) / 2,
                    _ => {
                        (u16::from(frame.rgba[a + i])
                            + u16::from(frame.rgba[b + i])
                            + u16::from(frame.rgba[c + i])
                            + u16::from(frame.rgba[d + i]))
                            / 4
                    }
                };
                rgba.push(v as u8);
            }
        }
    }
    let crop = Frame::new(width * 2, height * 2, rgba).map_err(|_| Error::InvalidFrame)?;
    engine.recognize(&crop, cancel)
}

/// Returns `Some(fallback_polarity)` when a frame has both substantial dark and
/// bright regions (e.g., a light document inside dark-mode window chrome).
pub fn fallback_polarity(frame: &Frame) -> Option<Polarity> {
    let count = u64::from(frame.width) * u64::from(frame.height);
    if count == 0 || frame.rgba.len() != count as usize * 4 {
        return None;
    }
    let (mut total, mut dark, mut bright) = (0u64, 0u64, 0u64);
    for p in frame.rgba.chunks_exact(4) {
        let luma = (77 * p[0] as u32 + 150 * p[1] as u32 + 29 * p[2] as u32) >> 8;
        let value = 255 - (255 - luma) * p[3] as u32 / 255;
        total += value as u64;
        if value <= 80 {
            dark += 1;
        } else if value >= 200 {
            bright += 1;
        }
    }
    if dark * 12 >= count && bright * 12 >= count {
        Some(if total < 128 * count {
            Polarity::Preserve
        } else {
            Polarity::Invert
        })
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scaling_and_boundaries() {
        let cancel = Cancel::default();
        let mut img = Frame {
            width: 60,
            height: 36,
            rgba: vec![0; 60 * 36 * 4],
        };
        assert!(Pixels::new(&img, &cancel, Polarity::Auto)
            .unwrap()
            .is_none());
        img.rgba.fill(255);
        img.rgba[0] = 244;
        assert!(Pixels::new(&img, &cancel, Polarity::Auto)
            .unwrap()
            .is_none());
        img.rgba[0..3].fill(0);
        let plane = Pixels::new(&img, &cancel, Polarity::Auto).unwrap().unwrap();
        assert_eq!(
            (plane.width, plane.height, plane.data.len()),
            (120, 72, 120 * 72)
        );
        assert_eq!(map(14, plane.width, img.width), 7);
        assert_eq!(map(-8, plane.height, img.height), 0);
        assert_eq!(map(1_000, plane.height, img.height), 36);
        img.rgba.pop();
        assert!(matches!(
            Pixels::new(&img, &cancel, Polarity::Auto),
            Err(Error::InvalidFrame)
        ));
    }
    #[test]
    fn oversized_frame_and_early_cancel() {
        let cancel = Cancel::default();
        let mut img = Frame {
            width: u32::MAX,
            height: u32::MAX,
            rgba: vec![],
        };
        assert!(matches!(
            Pixels::new(&img, &cancel, Polarity::Auto),
            Err(Error::InvalidFrame)
        ));
        img.width = 10;
        img.height = 10;
        img.rgba.resize(400, 255);
        cancel.cancel();
        assert!(matches!(
            Pixels::new(&img, &cancel, Polarity::Auto),
            Err(Error::Cancelled)
        ));
    }
    #[test]
    fn mixed_polarity_frames_offer_opposite_polarity_fallback() {
        // 80% dark chrome + 20% white paper -> Auto inverts, fallback preserves.
        let mut rgba = vec![30; 100 * 4];
        for p in rgba.chunks_exact_mut(4) {
            p[3] = 255;
        }
        for p in rgba[80 * 4..].chunks_exact_mut(4) {
            p[0] = 250;
            p[1] = 250;
            p[2] = 250;
        }
        let mixed = Frame::new(10, 10, rgba).unwrap();
        assert_eq!(fallback_polarity(&mixed), Some(Polarity::Preserve));

        // Uniform dark terminal (95% dark, 5% bright text) -> no fallback needed.
        let mut term = vec![20; 100 * 4];
        for p in term.chunks_exact_mut(4) {
            p[3] = 255;
        }
        for p in term[95 * 4..].chunks_exact_mut(4) {
            p[0] = 240;
            p[1] = 240;
            p[2] = 240;
        }
        let dark_term = Frame::new(10, 10, term).unwrap();
        assert_eq!(fallback_polarity(&dark_term), None);
    }
}

#[test]
fn solid_cursor_requires_uniform_block_and_bare_margin() {
    let mut frame = Frame::new(48, 40, vec![24; 48 * 40 * 4]).unwrap();
    for y in 7..27 {
        for x in 16..26 {
            let idx = ((y * frame.width + x) * 4) as usize;
            frame.rgba[idx..idx + 3].fill(190);
        }
    }
    assert_eq!(solid_cursor_left(&frame, [12, 4, 20, 27], 14), Some(16));
    let index = ((16 * frame.width + 20) * 4) as usize;
    frame.rgba[index..index + 3].fill(24);
    assert_eq!(solid_cursor_left(&frame, [12, 4, 20, 27], 14), None);
    frame.rgba[index..index + 3].fill(190);
    let adjacent = ((16 * frame.width + 15) * 4) as usize;
    frame.rgba[adjacent..adjacent + 3].fill(190);
    assert_eq!(solid_cursor_left(&frame, [12, 4, 20, 27], 14), None);
}
