//! The hotkey binds one foreground window before any UI change. The worker
//! converts exactly one native frame, without a path or a background stream.
use seam_core::{CaptureError, MacCaptureStage};

const OK: i32 = 0;
const DENIED: i32 = 1;
const UNSUPPORTED: i32 = 2;
const UNAVAILABLE: i32 = 3;
const CANCELLED: i32 = 4;

fn status(code: i32) -> Result<(), CaptureError> {
    match code {
        OK => Ok(()),
        DENIED => Err(CaptureError::Denied),
        UNSUPPORTED => Err(CaptureError::Unsupported),
        UNAVAILABLE => Err(CaptureError::Unavailable),
        CANCELLED => Err(CaptureError::Cancelled),
        // Matches the macOS-only additions to native/window.h.
        10 => Err(CaptureError::MacUnavailable(MacCaptureStage::Foreground)),
        11 => Err(CaptureError::MacUnavailable(MacCaptureStage::VisibleWindow)),
        12 => Err(CaptureError::MacUnavailable(MacCaptureStage::WindowChanged)),
        13 => Err(CaptureError::MacUnavailable(MacCaptureStage::ListTimeout)),
        14 => Err(CaptureError::MacUnavailable(MacCaptureStage::NotListed)),
        15 => Err(CaptureError::MacUnavailable(MacCaptureStage::Size)),
        16 => Err(CaptureError::MacUnavailable(MacCaptureStage::FrameTimeout)),
        17 => Err(CaptureError::MacUnavailable(MacCaptureStage::FrameMissing)),
        18 => Err(CaptureError::MacUnavailable(MacCaptureStage::FrameFormat)),
        19 => Err(CaptureError::MacUnavailable(
            MacCaptureStage::FrameUnreadable,
        )),
        _ => Err(CaptureError::Failed),
    }
}

/// OS row pitches may include padding, and the last row need not include it.
fn mapped_len(width: usize, height: usize, pitch: usize) -> Result<usize, CaptureError> {
    if !(1..=16384).contains(&width)
        || !(1..=16384).contains(&height)
        || width * height > 4096 * 4096
        || !(width * 4..=128 * 1024).contains(&pitch)
    {
        return Err(CaptureError::Unavailable);
    }
    Ok((height - 1) * pitch + width * 4)
}

fn convert<'a>(
    width: usize,
    height: usize,
    pitch: usize,
    row_at: impl Fn(usize) -> Option<&'a [u8]>,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<u8>, CaptureError> {
    mapped_len(width, height, pitch)?;
    let mut rgba = Vec::new();
    rgba.try_reserve_exact(width * height * 4)
        .map_err(|_| CaptureError::Failed)?;
    let mut visible = false;
    for index in 0..height {
        if index % 32 == 0 && cancelled() {
            rgba.fill(0);
            return Err(CaptureError::Cancelled);
        }
        let Some(row) = row_at(index * pitch).and_then(|row| row.get(..width * 4)) else {
            rgba.fill(0);
            return Err(CaptureError::Failed);
        };
        for pixel in row.chunks_exact(4) {
            if pixel[3] == 0 {
                // Never forward color values hidden behind transparent pixels.
                rgba.extend_from_slice(&[0; 4]);
            } else {
                visible |= (pixel[0] | pixel[1] | pixel[2]) != 0;
                rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
            }
        }
    }
    if !visible {
        return Err(CaptureError::Unavailable);
    }
    Ok(rgba)
}

#[cfg(target_os = "windows")]
pub use native::is_vscode_source;
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub use native::{capture, selected_window, Source};

#[cfg(any(target_os = "windows", target_os = "macos"))]
mod native {
    use super::*;
    use seam_core::{Cancel, Frame};
    use std::ffi::c_void;

    const FAILED: i32 = 5;
    const PROMPT: i32 = 6;

    // Matches native/window.h. Never serialize the selected handle or owner.
    #[repr(C)]
    pub struct Source {
        window: u64,
        owner: u32,
        status: i32,
    }

    #[repr(C)]
    struct Request {
        context: *mut c_void,
        cancelled: extern "C" fn(*mut c_void) -> i32,
        pixels: extern "C" fn(*mut c_void, *const u8, usize, usize, usize) -> i32,
    }

    struct Receiver<'a> {
        cancel: &'a Cancel,
        frame: Option<Frame>,
    }

    unsafe extern "C" {
        fn seam_selected_window() -> Source;
        fn seam_capture_window(target: Source, request: Request) -> i32;
        #[cfg(target_os = "windows")]
        fn seam_source_is_vscode(target: *const Source) -> i32;
    }

    extern "C" fn cancelled(context: *mut c_void) -> i32 {
        // SAFETY: Both adapters call these callbacks synchronously, only while
        // the Receiver is live, and only from the original worker thread.
        let receiver = unsafe { &*context.cast::<Receiver<'_>>() };
        i32::from(receiver.cancel.is_cancelled())
    }

    extern "C" fn pixels(
        context: *mut c_void,
        data: *const u8,
        width: usize,
        height: usize,
        pitch: usize,
    ) -> i32 {
        // SAFETY: Same lifetime as cancelled(); callbacks never overlap.
        let receiver = unsafe { &mut *context.cast::<Receiver<'_>>() };
        if data.is_null() || receiver.frame.is_some() {
            return FAILED;
        }
        // SAFETY: Native code checks BGRA format and holds the mapping with
        // these dimensions and row pitch. convert validates offsets before
        // it calls row_at. Padding can be uninitialized: never slice it.
        let row_at =
            |offset| Some(unsafe { std::slice::from_raw_parts(data.add(offset), width * 4) });
        let rgba = match convert(width, height, pitch, row_at, || {
            receiver.cancel.is_cancelled()
        }) {
            Ok(rgba) => rgba,
            Err(CaptureError::Cancelled) => return CANCELLED,
            Err(CaptureError::Unavailable) => return UNAVAILABLE,
            Err(_) => return FAILED,
        };
        match Frame::new(width as u32, height as u32, rgba) {
            Ok(frame) => {
                receiver.frame = Some(frame);
                OK
            }
            Err(_) => UNAVAILABLE,
        }
    }

    /// Invoke at the hotkey edge, before scheduling a worker or showing Seam.
    pub fn selected_window() -> Result<Source, CaptureError> {
        // SAFETY: No input pointers; returns a plain, owned record by value.
        let source = unsafe { seam_selected_window() };
        if source.status != PROMPT {
            status(source.status)?;
            if source.owner == 0 || source.window == 0 {
                return Err(CaptureError::Unavailable);
            }
        }
        Ok(source)
    }

    #[cfg(target_os = "windows")]
    pub fn is_vscode_source(source: &Source) -> bool {
        // SAFETY: Native reads this plain record only during this call.
        unsafe { seam_source_is_vscode(source) == 1 }
    }

    /// Invoke on a blocking worker, never the UI thread.
    pub fn capture(source: Source, cancel: &Cancel) -> Result<Frame, CaptureError> {
        if cancel.is_cancelled() {
            return Err(CaptureError::Cancelled);
        }
        let mut receiver = Receiver {
            cancel,
            frame: None,
        };
        let request = Request {
            context: std::ptr::from_mut(&mut receiver).cast(),
            cancelled,
            pixels,
        };
        // SAFETY: Native completion handlers never retain Request. The Rust
        // callbacks, if called, run synchronously before this function returns.
        let result = unsafe { seam_capture_window(source, request) };
        if cancel.is_cancelled() {
            return Err(CaptureError::Cancelled);
        }
        status(result)?;
        receiver.frame.ok_or(CaptureError::Unavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_native_codes_are_sanitized_stage_values() {
        use seam_core::Fault;
        for (native, stage) in [
            (10, MacCaptureStage::Foreground),
            (11, MacCaptureStage::VisibleWindow),
            (12, MacCaptureStage::WindowChanged),
            (13, MacCaptureStage::ListTimeout),
            (14, MacCaptureStage::NotListed),
            (15, MacCaptureStage::Size),
            (16, MacCaptureStage::FrameTimeout),
            (17, MacCaptureStage::FrameMissing),
            (18, MacCaptureStage::FrameFormat),
            (19, MacCaptureStage::FrameUnreadable),
        ] {
            assert_eq!(
                status(native).map_err(Fault::from),
                Err(Fault::MacUnavailable(stage))
            );
        }
        assert_eq!(status(20).map_err(Fault::from), Err(Fault::Failed));
    }

    fn unpack(
        input: &[u8],
        width: usize,
        height: usize,
        pitch: usize,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<u8>, CaptureError> {
        convert(
            width,
            height,
            pitch,
            |offset| input.get(offset..),
            cancelled,
        )
    }

    #[test]
    fn swizzles_bgra_ignores_padding_and_hides_transparent_pixels() {
        let source = [
            1, 2, 3, 255, 7, 8, 9, 0, 77, 99, 4, 5, 6, 125, 8, 9, 10, 255,
        ];
        assert_eq!(
            unpack(&source, 2, 2, 10, || false).unwrap(),
            [3, 2, 1, 255, 0, 0, 0, 0, 6, 5, 4, 125, 10, 9, 8, 255]
        );
    }

    #[test]
    fn accepts_ultrawide_pixel_width_without_logical_scaling() {
        assert_eq!(mapped_len(5120, 2160, 20480).unwrap(), 5120 * 2160 * 4);
        assert_eq!(mapped_len(4096, 4096, 16384).unwrap(), 4096 * 4096 * 4);
    }

    #[test]
    fn rejects_short_overflow_and_oversized_mappings() {
        for (w, h, pitch) in [
            (0, 1, 4),
            (1, 0, 4),
            (1, 1, 3),
            (4096, 4097, 16384),
            (usize::MAX, usize::MAX, usize::MAX),
            (1, 1, usize::MAX),
        ] {
            assert!(mapped_len(w, h, pitch).is_err());
        }
        assert!(unpack(&[0; 7], 1, 2, 4, || false).is_err());
    }

    #[test]
    fn blank_or_occluded_frames_do_not_reach_ocr() {
        assert!(matches!(
            unpack(&[0, 0, 0, 255, 14, 12, 99, 0], 2, 1, 8, || false),
            Err(CaptureError::Unavailable)
        ));
    }

    #[test]
    fn interrupted_conversion_drops_partial_frame() {
        let calls = std::cell::Cell::new(0);
        assert!(matches!(
            unpack(&[255; 132], 1, 33, 4, || {
                calls.set(calls.get() + 1);
                calls.get() > 1
            }),
            Err(CaptureError::Cancelled)
        ));
    }

    #[test]
    fn native_error_protocol_fails_closed() {
        assert!(status(0).is_ok());
        assert!(matches!(status(1), Err(CaptureError::Denied)));
        assert!(matches!(status(2), Err(CaptureError::Unsupported)));
        assert!(matches!(status(3), Err(CaptureError::Unavailable)));
        assert!(matches!(status(4), Err(CaptureError::Cancelled)));
        assert!(matches!(status(5), Err(CaptureError::Failed)));
        assert!(matches!(status(6), Err(CaptureError::Failed)));
        assert!(matches!(status(42), Err(CaptureError::Failed)));
    }
}
