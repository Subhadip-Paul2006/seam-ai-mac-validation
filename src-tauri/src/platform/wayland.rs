//! One portal session per capture; never read XWayland or a screenshot URI.
//! Each session gets a private bus connection. Dropping it also dismisses a
//! pending portal request if cancellation wins before CreateSession returns.
use futures_util::StreamExt;
use gst::prelude::*;
use gstreamer as gst;
use seam_core::{Cancel, CaptureError, Frame};
use std::collections::HashMap;
use std::os::fd::{AsRawFd, OwnedFd};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Duration;
use tokio::time::{sleep, timeout};
use zbus::{
    zvariant::{OwnedObjectPath, OwnedValue, Value},
    Connection, Proxy,
};

const DESKTOP: &str = "org.freedesktop.portal.Desktop";
const ROOT: &str = "/org/freedesktop/portal/desktop";
const SCREEN: &str = "org.freedesktop.portal.ScreenCast";
const KEYS: &str = "org.freedesktop.portal.GlobalShortcuts";
const SHORTCUT: &str = "seam_capture";
const POLL: Duration = Duration::from_millis(20);
type Result<T> = std::result::Result<T, CaptureError>;
type Reply = HashMap<String, OwnedValue>;
type Options<'a> = HashMap<&'static str, Value<'a>>;

// A forwarded TCP session bus cannot transport portal file descriptors and
// is outside Seam's local IPC boundary. Never try an alternate transport.
async fn local_bus() -> Result<Connection> {
    let address =
        std::env::var("DBUS_SESSION_BUS_ADDRESS").map_err(|_| CaptureError::Unsupported)?;
    if !address.starts_with("unix:") || address.contains(';') {
        return Err(CaptureError::Unsupported);
    }
    zbus::connection::Builder::address(address.as_str())
        .map_err(failure)?
        .build()
        .await
        .map_err(failure)
}

fn failure(err: zbus::Error) -> CaptureError {
    if let zbus::Error::MethodError(name, ..) = err {
        return match name.as_str() {
            "org.freedesktop.portal.Error.NotAllowed"
            | "org.freedesktop.DBus.Error.AccessDenied" => CaptureError::Denied,
            "org.freedesktop.DBus.Error.UnknownMethod"
            | "org.freedesktop.DBus.Error.UnknownInterface"
            | "org.freedesktop.DBus.Error.ServiceUnknown"
            | "org.freedesktop.portal.Error.NotFound" => CaptureError::Unsupported,
            _ => CaptureError::Unavailable,
        };
    }
    CaptureError::Unavailable
}

fn response(code: u32, fields: Reply) -> Result<Reply> {
    match code {
        0 => Ok(fields),
        1 => Err(CaptureError::Cancelled),
        // The portal reports 2 for all other failures, not just denial.
        _ => Err(CaptureError::Failed),
    }
}

// Register the signal before making the call, as a backend may respond
// synchronously. A dedicated connection has exactly one request in flight.
async fn request<B>(proxy: &Proxy<'_>, method: &str, args: &B) -> Result<Reply>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    let bus = proxy.connection();
    let sender = bus
        .unique_name()
        .ok_or(CaptureError::Unavailable)?
        .as_str()
        .trim_start_matches(':')
        .replace('.', "_");
    let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{method}");
    let handle = Proxy::new(
        bus,
        DESKTOP,
        path.as_str(),
        "org.freedesktop.portal.Request",
    )
    .await
    .map_err(failure)?;
    let mut responses = handle.receive_signal("Response").await.map_err(failure)?;
    let returned: OwnedObjectPath = proxy.call(method, args).await.map_err(failure)?;
    if returned.as_str() != path {
        return Err(CaptureError::Unsupported);
    }
    let message = responses.next().await.ok_or(CaptureError::Unavailable)?;
    let (code, fields) = message.body().deserialize().map_err(failure)?;
    response(code, fields)
}

fn opts(method: &'static str) -> Options<'static> {
    HashMap::from([("handle_token", Value::from(method))])
}

struct Session<'a> {
    api: Proxy<'a>,
    path: OwnedObjectPath,
    handle: Proxy<'a>,
}
impl<'a> Session<'a> {
    async fn new(bus: &'a Connection, name: &'static str) -> Result<Self> {
        let api = Proxy::new(bus, DESKTOP, ROOT, name)
            .await
            .map_err(failure)?;
        let mut options = opts("CreateSession");
        options.insert("session_handle_token", Value::from("seam"));
        let mut fields = request(&api, "CreateSession", &(options,)).await?;
        let name = String::try_from(
            fields
                .remove("session_handle")
                .ok_or(CaptureError::Failed)?,
        )
        .map_err(|_| CaptureError::Failed)?;
        let path = OwnedObjectPath::try_from(name).map_err(|_| CaptureError::Failed)?;
        let handle = Proxy::new(bus, DESKTOP, path.clone(), "org.freedesktop.portal.Session")
            .await
            .map_err(failure)?;
        Ok(Self { api, path, handle })
    }

    async fn watch<T>(&self, operation: impl std::future::Future<Output = Result<T>>) -> Result<T> {
        let mut closed = self
            .handle
            .receive_signal("Closed")
            .await
            .map_err(failure)?;
        tokio::select! {
            biased;
            _ = closed.next() => Err(CaptureError::Denied),
            result = operation => result,
        }
    }

    async fn close(&self) {
        let _ = timeout(
            Duration::from_millis(250),
            self.handle.call::<_, _, ()>("Close", &()),
        )
        .await;
    }
}

fn one_source(mut streams: Vec<(u32, Reply)>) -> Result<(u32, Option<u64>)> {
    if streams.len() != 1 {
        return Err(CaptureError::Unavailable);
    }
    let (id, mut info) = streams.pop().ok_or(CaptureError::Unavailable)?;
    if id == u32::MAX {
        return Err(CaptureError::Unavailable);
    }
    let serial = info
        .remove("pipewire-serial")
        .map(u64::try_from)
        .transpose()
        .map_err(|_| CaptureError::Failed)?;
    Ok((id, serial))
}

async fn choose(session: &Session<'_>) -> Result<(Frame, u64)> {
    let api = &session.api;
    let available: u32 = api
        .get_property("AvailableSourceTypes")
        .await
        .map_err(failure)?;
    let sources = available & 3; // Only offered windows or monitors, never virtual displays.
    if sources == 0 {
        return Err(CaptureError::Unsupported);
    }
    let mut options = opts("SelectSources");
    options.insert("types", Value::from(sources));
    options.insert("multiple", Value::from(false));
    // Defaults: no persistence, no restore token, hidden cursor.
    let start = std::time::Instant::now();
    request(api, "SelectSources", &(&session.path, options)).await?;
    let mut fields = request(api, "Start", &(&session.path, "", opts("Start"))).await?;
    let picker = seam_core::millis(start.elapsed());
    let streams = fields.remove("streams").ok_or(CaptureError::Unavailable)?;
    let (node, serial) = one_source(streams.try_into().map_err(|_| CaptureError::Failed)?)?;
    let fd: zbus::zvariant::OwnedFd = api
        .call("OpenPipeWireRemote", &(&session.path, Options::new()))
        .await
        .map_err(failure)?;
    Ok((frame(fd.into(), node, serial).await?, picker))
}

// Scoped stop covers cancellation, disappearing windows and early returns.
struct Playback(gst::Pipeline);
impl Drop for Playback {
    fn drop(&mut self) {
        let _ = self.0.set_state(gst::State::Null);
    }
}

async fn frame(fd: OwnedFd, node: u32, serial: Option<u64>) -> Result<Frame> {
    let source = gst::ElementFactory::make("pipewiresrc")
        .property("fd", fd.as_raw_fd())
        .property("num-buffers", 1i32)
        .build()
        .map_err(|_| CaptureError::Unsupported)?;
    if let Some(serial) = serial.filter(|_| source.find_property("target-object").is_some()) {
        source.set_property("target-object", serial.to_string());
    } else {
        // Older portals only provide a node ID, scoped to this one remote.
        source.set_property("path", node.to_string());
    }
    read_source(source).await
}

async fn read_source(source: gst::Element) -> Result<Frame> {
    let pipeline = Playback(gst::Pipeline::new());
    let convert = gst::ElementFactory::make("videoconvert")
        .build()
        .map_err(|_| CaptureError::Unsupported)?;
    let caps = gst::Caps::builder("video/x-raw")
        .field("format", "RGBA")
        .build();
    let sink = gstreamer_app::AppSink::builder()
        .caps(&caps)
        .max_buffers(1)
        .sync(false)
        .enable_last_sample(false)
        .wait_on_eos(false)
        .build();
    let chain = [&source, &convert, sink.upcast_ref()];
    pipeline
        .0
        .add_many(chain)
        .map_err(|_| CaptureError::Failed)?;
    gst::Element::link_many(chain).map_err(|_| CaptureError::Failed)?;
    let bus = pipeline.0.bus().ok_or(CaptureError::Failed)?;
    pipeline
        .0
        .set_state(gst::State::Playing)
        .map_err(|_| CaptureError::Unavailable)?;
    let sample = timeout(Duration::from_secs(4), async {
        loop {
            if bus.pop_filtered(&[gst::MessageType::Error]).is_some() {
                return Err(CaptureError::Unavailable);
            }
            if let Some(sample) = sink.try_pull_sample(gst::ClockTime::ZERO) {
                return Ok(sample);
            }
            if sink.is_eos() {
                return Err(CaptureError::Unavailable);
            }
            sleep(Duration::from_millis(8)).await;
        }
    })
    .await
    .map_err(|_| CaptureError::Unavailable)??;
    extract(&sample)
}

fn extract(sample: &gst::Sample) -> Result<Frame> {
    use gstreamer_video::{VideoCropMeta, VideoFormat, VideoInfo, VideoMeta};
    let info = VideoInfo::from_caps(sample.caps().ok_or(CaptureError::Failed)?)
        .map_err(|_| CaptureError::Failed)?;
    if info.format() != VideoFormat::Rgba {
        return Err(CaptureError::Failed);
    }
    let buffer = sample.buffer().ok_or(CaptureError::Failed)?;
    if buffer.flags().intersects(
        gst::BufferFlags::CORRUPTED | gst::BufferFlags::GAP | gst::BufferFlags::DECODE_ONLY,
    ) {
        return Err(CaptureError::Unavailable);
    }
    let (offset, stride) = match buffer.meta::<VideoMeta>() {
        Some(meta)
            if meta.n_planes() == 1
                && meta.format() == info.format()
                && meta.width() == info.width()
                && meta.height() == info.height() =>
        {
            (meta.offset()[0], meta.stride()[0])
        }
        Some(_) => return Err(CaptureError::Failed),
        None => (info.offset()[0], info.stride()[0]),
    };
    // PipeWire can describe a visible crop inside the backing buffer. Do
    // not expose padding or any pixels outside that rectangle to the OCR.
    let (x, y, width, height) = buffer.meta::<VideoCropMeta>().map(|m| m.rect()).unwrap_or((
        0,
        0,
        info.width(),
        info.height(),
    ));
    if x.checked_add(width).is_none_or(|end| end > info.width())
        || y.checked_add(height).is_none_or(|end| end > info.height())
        || info.width() > stride.unsigned_abs() / 4
    {
        return Err(CaptureError::Failed);
    }
    let start = row_start(offset, stride, y as usize)?
        .checked_add(x as usize * 4)
        .ok_or(CaptureError::Failed)?;
    let data = buffer.map_readable().map_err(|_| CaptureError::Failed)?;
    pack(data.as_slice(), width, height, start, stride)
}

fn row_start(offset: usize, stride: i32, y: usize) -> Result<usize> {
    let delta = y
        .checked_mul(stride.unsigned_abs() as usize)
        .ok_or(CaptureError::Failed)?;
    if stride < 0 {
        offset.checked_sub(delta)
    } else {
        offset.checked_add(delta)
    }
    .ok_or(CaptureError::Failed)
}

fn pack(bytes: &[u8], width: u32, height: u32, offset: usize, stride: i32) -> Result<Frame> {
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 || pixels > 4096 * 4096 {
        return Err(CaptureError::Failed);
    }
    let row = width as usize * 4;
    if (stride.unsigned_abs() as usize) < row {
        return Err(CaptureError::Failed);
    }
    // Common PipeWire layout. Copy only the visible contiguous region.
    if stride > 0 && stride as usize == row {
        let end = offset
            .checked_add(pixels as usize * 4)
            .ok_or(CaptureError::Failed)?;
        let visible = bytes.get(offset..end).ok_or(CaptureError::Failed)?;
        return Frame::new(width, height, visible.to_vec());
    }
    let mut rgba = Vec::with_capacity(pixels as usize * 4);
    for y in 0..height as usize {
        let start = row_start(offset, stride, y)?;
        let data = bytes
            .get(start..)
            .and_then(|b| b.get(..row))
            .ok_or(CaptureError::Failed)?;
        rgba.extend_from_slice(data);
    }
    Frame::new(width, height, rgba)
}

async fn stopped(cancel: impl Fn() -> bool) {
    while !cancel() {
        sleep(POLL).await;
    }
}

fn run<T>(future: impl std::future::Future<Output = Result<T>>) -> Result<T> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| CaptureError::Unavailable)?;
    runtime.block_on(future)
}

/// Call from Seam's synchronous capture worker, never the main GTK thread.
pub fn capture(cancel: &Cancel) -> Result<(Frame, u64)> {
    if cancel.is_cancelled() {
        return Err(CaptureError::Cancelled);
    }
    gst::init().map_err(|_| CaptureError::Unsupported)?;
    for name in ["pipewiresrc", "videoconvert", "appsink"] {
        gst::ElementFactory::find(name).ok_or(CaptureError::Unsupported)?;
    }
    run(async {
        let interrupted = stopped(|| cancel.is_cancelled());
        tokio::pin!(interrupted);
        let bus = tokio::select! {
            biased;
            _ = &mut interrupted => return Err(CaptureError::Cancelled),
            connected = local_bus() => connected?,
        };
        let session = tokio::select! {
            biased;
            _ = &mut interrupted => return Err(CaptureError::Cancelled),
            opened = Session::new(&bus, SCREEN) => opened?,
        };
        let result = tokio::select! {
            biased;
            _ = &mut interrupted => Err(CaptureError::Cancelled),
            result = session.watch(choose(&session)) => result,
        };
        session.close().await;
        if cancel.is_cancelled() {
            return Err(CaptureError::Cancelled);
        }
        result
    })
}

pub struct ShortcutSession(Arc<AtomicBool>);
impl Drop for ShortcutSession {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

pub fn shortcuts(
    trigger: impl Fn() + Send + Sync + 'static,
    status: impl Fn(String) + Send + Sync + 'static,
) -> ShortcutSession {
    let stop = Arc::new(AtomicBool::new(false));
    let guard = ShortcutSession(stop.clone());
    let status = Arc::new(status);
    let report = status.clone();
    let started = std::thread::Builder::new().name("seam-shortcuts".into()).spawn(move || {
        let ended = ||stop.load(Ordering::Acquire);
        let result = run(async {
            let cancelled = stopped(ended);
            tokio::pin!(cancelled);
            let bus = tokio::select! {
                _ = &mut cancelled => return Ok(()),
                connected = local_bus() => connected?,
            };
            let session = tokio::select! {
                _ = &mut cancelled => return Ok(()),
                opened = Session::new(&bus, KEYS) => opened?,
            };
            let result = tokio::select! {
                biased;
                _ = &mut cancelled => Ok(()),
                result = session.watch(bind(&session, ||if !ended() {trigger()}, &*report)) => result,
            };
            session.close().await;
            result
        });
        if let Err(error) = result {
            if !ended() {
                let why = match error {
                    CaptureError::Cancelled => "Shortcut setup cancelled.",
                    CaptureError::Denied => "Shortcut permission denied or revoked.",
                    CaptureError::Failed => "Shortcut not assigned. Check conflicts in desktop settings.",
                    _ => "Global shortcut portal unavailable.",
                };
                report(format!("{why} Use manual capture."));
            }
        }
    });
    if started.is_err() {
        status("Shortcut worker unavailable. Use manual capture.".into());
    }
    guard
}

type Bindings = Vec<(String, Reply)>;

fn shortcut_text(bindings: Bindings) -> Result<String> {
    let (_, mut info) = bindings
        .into_iter()
        .find(|(id, _)| id == SHORTCUT)
        .ok_or(CaptureError::Failed)?;
    let name = info
        .remove("trigger_description")
        .and_then(|v| String::try_from(v).ok())
        .filter(|s| !s.trim().is_empty())
        .ok_or(CaptureError::Failed)?;
    Ok(format!(
        "{} · Choose a source each time",
        name.chars()
            .filter(|c| !c.is_control())
            .take(64)
            .collect::<String>()
    ))
}

async fn bind(session: &Session<'_>, trigger: impl Fn(), status: impl Fn(String)) -> Result<()> {
    let mut signals = session.api.receive_all_signals().await.map_err(failure)?;
    let info = Options::from([
        (
            "description",
            Value::from("Choose a window or display for Seam"),
        ),
        ("preferred_trigger", Value::from("CTRL+SHIFT+space")),
    ]);
    let mut reply = request(
        &session.api,
        "BindShortcuts",
        &(
            &session.path,
            vec![(SHORTCUT, info)],
            "",
            opts("BindShortcuts"),
        ),
    )
    .await?;
    let keys = reply.remove("shortcuts").ok_or(CaptureError::Failed)?;
    status(shortcut_text(
        keys.try_into().map_err(|_| CaptureError::Failed)?,
    )?);
    let mut pressed = false;
    while let Some(message) = signals.next().await {
        let header = message.header();
        match header.member().map(|m| m.as_str()) {
            Some(name @ ("Activated" | "Deactivated")) => {
                let (path, key, _, _): (OwnedObjectPath, String, u64, Reply) =
                    message.body().deserialize().map_err(failure)?;
                if path == session.path
                    && key == SHORTCUT
                    && edge(&mut pressed, name == "Activated")
                {
                    trigger();
                }
            }
            Some("ShortcutsChanged") => {
                let (path, keys): (OwnedObjectPath, Bindings) =
                    message.body().deserialize().map_err(failure)?;
                if path == session.path {
                    pressed = false;
                    status(shortcut_text(keys)?);
                }
            }
            _ => (),
        }
    }
    Err(CaptureError::Unavailable)
}

fn edge(pressed: &mut bool, down: bool) -> bool {
    let fire = down && !*pressed;
    *pressed = down;
    fire
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_portal_source_only() {
        assert!(one_source(vec![]).is_err());
        assert!(one_source(vec![(4, Reply::new()), (5, Reply::new())]).is_err());
        assert!(one_source(vec![(u32::MAX, Reply::new())]).is_err());
        assert!(matches!(one_source(vec![(4, Reply::new())]), Ok((4, None))));
        let properties = Reply::from([("pipewire-serial".into(), OwnedValue::from(12u64))]);
        assert!(matches!(
            one_source(vec![(4, properties)]),
            Ok((4, Some(12)))
        ));
    }

    #[test]
    fn distinguishes_portal_cancel_from_failure() {
        assert!(matches!(
            response(1, Reply::new()),
            Err(CaptureError::Cancelled)
        ));
        assert!(matches!(
            response(2, Reply::new()),
            Err(CaptureError::Failed)
        ));
        assert!(response(0, Reply::new()).is_ok());
    }

    #[test]
    fn trigger_only_when_bound_and_not_held() {
        assert!(shortcut_text(vec![]).is_err());
        assert!(shortcut_text(vec![(SHORTCUT.to_string(), Reply::new())]).is_err());
        let mut pressed = false;
        let count = [true, true, true, false, false, true]
            .into_iter()
            .filter(|&down| edge(&mut pressed, down))
            .count();
        assert_eq!(count, 2);
    }

    #[test]
    fn strips_row_padding_and_rejects_truncated_frames() {
        let data = [0, 1, 2, 3, 4, 0, 0, 0, 0, 5, 6, 7, 8];
        assert_eq!(
            pack(&data, 1, 2, 1, 8).unwrap().rgba,
            [1, 2, 3, 4, 5, 6, 7, 8]
        );
        assert_eq!(
            pack(&data, 1, 2, 9, -8).unwrap().rgba,
            [5, 6, 7, 8, 1, 2, 3, 4]
        );
        assert!(pack(&data[..12], 1, 2, 1, 8).is_err());
        assert!(pack(&data, 1, 2, 0, -8).is_err());
        assert!(pack(&data, 2, 1, 0, 4).is_err());
        assert!(pack(&data, u32::MAX, u32::MAX, 0, 4).is_err());
    }

    #[test]
    fn synthetic_gstreamer_source_consumes_a_single_frame() {
        gst::init().unwrap();
        let source = gst::ElementFactory::make("videotestsrc")
            .property("num-buffers", 1i32)
            .build()
            .unwrap();
        let frame = run(read_source(source)).unwrap();
        assert_eq!(
            frame.rgba.len(),
            frame.width as usize * frame.height as usize * 4
        );
        assert!(frame.rgba.chunks_exact(4).any(|px| px[0] > 0));
    }

    #[test]
    #[ignore = "Needs GStreamer pngdec and local Tesseract"]
    fn synthetic_window_through_gstreamer_and_ocr() {
        gst::init().unwrap();
        let source = gst::parse::bin_from_description("filesrc name=file ! pngdec", true).unwrap();
        source.by_name("file").unwrap().set_property(
            "location",
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../fixtures/ocr/terminal-light.png"
            ),
        );
        let frame = run(read_source(source.upcast())).unwrap();
        let mut reader = seam_ocr::Ocr::load(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("resources/ocr")
                .as_path(),
        )
        .unwrap();
        let words = reader.recognize(&frame, &Cancel::default()).unwrap();
        let result = seam_core::tasks::act(seam_core::tasks::classify(
            &words,
            frame.width,
            frame.height,
        ));
        assert!(
            matches!(result.task, seam_core::Task::Terminal {command,..} if command=="git status")
        );
    }

    #[test]
    fn cropped_source_only_passes_visible_pixels_to_ocr() {
        gst::init().unwrap();
        let info = gstreamer_video::VideoInfo::builder(gstreamer_video::VideoFormat::Rgba, 3, 2)
            .build()
            .unwrap();
        let caps = info.to_caps().unwrap();
        let sample = |rect| {
            let mut pixels = gst::Buffer::from_mut_slice((1u8..=24).collect::<Vec<_>>());
            gstreamer_video::VideoCropMeta::add(pixels.get_mut().unwrap(), rect);
            gst::Sample::builder().caps(&caps).buffer(&pixels).build()
        };
        let visible = extract(&sample((1, 0, 1, 2))).unwrap();
        assert_eq!((visible.width, visible.height), (1, 2));
        assert_eq!(visible.rgba, [5, 6, 7, 8, 17, 18, 19, 20]);
        assert!(extract(&sample((2, 0, 2, 2))).is_err());
        assert!(extract(&sample((0, 1, 2, 2))).is_err());
    }

    #[test]
    fn cancelled_request_stops_before_desktop_access() {
        let cancel = Cancel::default();
        cancel.cancel();
        assert_eq!(capture(&cancel).err(), Some(CaptureError::Cancelled));
    }

    #[test]
    fn decodes_typed_portal_responses_over_dbus_wire_format() {
        let attrs = Options::from([("pipewire-serial", Value::from(110u64))]);
        let keys = Options::from([("trigger_description", Value::from("Alt+Space"))]);
        let fields = Options::from([
            ("streams", Value::from(vec![(1u32, attrs)])),
            ("shortcuts", Value::from(vec![(SHORTCUT, keys)])),
        ]);
        let signal = zbus::Message::signal(ROOT, "org.freedesktop.portal.Request", "Response")
            .unwrap()
            .build(&(0u32, fields))
            .unwrap();
        let (code, body) = signal.body().deserialize().unwrap();
        let mut fields = response(code, body).unwrap();
        let streams = fields.remove("streams").unwrap().try_into().unwrap();
        assert_eq!(one_source(streams).unwrap(), (1, Some(110)));
        let bindings = fields.remove("shortcuts").unwrap().try_into().unwrap();
        assert!(shortcut_text(bindings).unwrap().starts_with("Alt+Space"));
    }
}
