//! Minimal Tesseract 5 C ABI. One private handle per worker; no CLI or file-based recognition.
use super::Error;
use libloading::Library;
use std::{
    ffi::{c_char, c_int, c_void, CStr},
    sync::LazyLock,
};

pub(super) type Handle = *mut c_void;
pub(super) type CancelFn = unsafe extern "C" fn(Handle, c_int) -> bool;

// Bind only the in-process functions we use. Every symbol is required, and
// the library outlives all pointers. Signatures follow include/tesseract/capi.h.
macro_rules! binding {
    ($($name:ident($($arg:ty),*) $(-> $ret:ty)?;)+) => {
        #[allow(non_snake_case)]
        pub(super) struct Native {
            _library: Library,
            $(pub(super) $name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)+
        }
        impl Native {
            fn open() -> Result<Self, Error> {
                let lib = system_library()?;
                // SAFETY: a trusted system installation of the v5 ABI is a prerequisite.
                unsafe {
                    let version = lib.get::<unsafe extern "C" fn() -> *const c_char>(b"TessVersion\0")
                        .map_err(|_| Error::Runtime)?;
                    let ver = version();
                    if ver.is_null() || !supported_version(CStr::from_ptr(ver).to_bytes()) {
                        return Err(Error::Runtime);
                    }
                    Ok(Self {
                        $($name: *lib.get(concat!(stringify!($name), "\0").as_bytes())
                              .map_err(|_| Error::Runtime)?,)+
                        _library: lib,
                    })
                }
            }
        }
    }
}
fn supported_version(version: &[u8]) -> bool {
    version
        .strip_prefix(b"v")
        .unwrap_or(version)
        .starts_with(b"5.")
}

#[test]
fn accepts_windows_version_prefix_only_for_tesseract_five() {
    assert!(supported_version(b"5.5.3"));
    assert!(supported_version(b"v5.5.3.20260724"));
    for version in [b"4.1".as_slice(), b"v4.1", b"6.0", b"v6.0", b"", b"vv5.5"] {
        assert!(!supported_version(version));
    }
}
binding! {
    TessBaseAPICreate() -> Handle;
    TessBaseAPIDelete(Handle);
    TessBaseAPIInit5(Handle, *const c_char, c_int, *const c_char, c_int, *mut *mut c_char,
        c_int, *mut *mut c_char, *mut *mut c_char, usize, c_int) -> c_int;
    TessBaseAPISetPageSegMode(Handle, c_int);
    TessBaseAPISetImage(Handle, *const u8, c_int, c_int, c_int, c_int);
    TessBaseAPISetSourceResolution(Handle, c_int);
    TessBaseAPIRecognize(Handle, Handle) -> c_int;
    TessBaseAPIGetIterator(Handle) -> Handle;
    TessBaseAPIClear(Handle);
    TessMonitorCreate() -> Handle;
    TessMonitorSetCancelFunc(Handle, CancelFn);
    TessMonitorSetCancelThis(Handle, Handle);
    TessMonitorSetDeadlineMSecs(Handle, c_int);
    TessMonitorDelete(Handle);
    TessResultIteratorGetPageIterator(Handle) -> Handle;
    TessPageIteratorBoundingBox(Handle, c_int, *mut c_int, *mut c_int, *mut c_int, *mut c_int) -> c_int;
    TessResultIteratorGetUTF8Text(Handle, c_int) -> *mut c_char;
    TessResultIteratorConfidence(Handle, c_int) -> f32;
    TessResultIteratorNext(Handle, c_int) -> c_int;
    TessResultIteratorDelete(Handle);
    TessDeleteText(*mut c_char);
}

// Keep the dynamic runtime loaded for the process lifetime. Builds of Tesseract
// may start OpenMP workers that outlive an individual recognizer; unloading the
// shared library on Ocr::drop can leave those workers running unmapped code.
// Each Ocr still deletes its own handle. This cache holds no frame or OCR result.
static NATIVE: LazyLock<Result<Native, Error>> = LazyLock::new(Native::open);

pub(super) fn runtime() -> Result<&'static Native, Error> {
    NATIVE.as_ref().map_err(|_| Error::Runtime)
}

// Never load libraries from the screenshot, a working directory or a model directory.
// Installers on Windows place their dependency closure beside the executable.
#[cfg(windows)]
fn system_library() -> Result<Library, Error> {
    use libloading::os::windows::{
        Library as WinLib, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
    };
    let exe = std::env::current_exe().map_err(|_| Error::Runtime)?;
    let dir = exe.parent().ok_or(Error::Runtime)?;
    for name in [
        "tesseract55.dll",
        "tesseract54.dll",
        "tesseract53.dll",
        "libtesseract-5.dll",
        "tesseract.dll",
    ] {
        // SAFETY: dependencies are restricted to the install directory and System32.
        let flags = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32;
        if let Ok(lib) = unsafe { WinLib::load_with_flags(dir.join(name), flags) } {
            return Ok(lib.into());
        }
    }
    Err(Error::Runtime)
}

#[cfg(not(windows))]
fn system_library() -> Result<Library, Error> {
    #[cfg(target_os = "macos")]
    let paths = [
        "/opt/homebrew/opt/tesseract/lib/libtesseract.5.dylib",
        "/usr/local/opt/tesseract/lib/libtesseract.5.dylib",
    ];
    #[cfg(not(target_os = "macos"))]
    let paths = [
        "/usr/lib/x86_64-linux-gnu/libtesseract.so.5",
        "/usr/lib/aarch64-linux-gnu/libtesseract.so.5",
        "/usr/lib64/libtesseract.so.5",
        "/usr/lib64/libtesseract.so.5.5",
        "/usr/lib/libtesseract.so.5",
    ];
    for path in paths {
        // SAFETY: only known OS/Homebrew install paths containing the versioned ABI.
        if let Ok(lib) = unsafe { Library::new(path) } {
            return Ok(lib);
        }
    }
    Err(Error::Runtime)
}
