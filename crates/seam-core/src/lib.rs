//! Pure state and policy. No desktop session, filesystem, shell, or network.
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

pub mod shortcut;
pub mod tasks;

/// In-memory macOS diagnostics. No source identity or capture content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MacCaptureStage {
    Foreground,
    VisibleWindow,
    WindowChanged,
    ListTimeout,
    NotListed,
    Size,
    FrameTimeout,
    FrameMissing,
    FrameFormat,
    FrameUnreadable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureError {
    Denied,
    Unsupported,
    Unavailable,
    MacUnavailable(MacCaptureStage),
    Cancelled,
    Failed,
}

pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}
impl Frame {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, CaptureError> {
        let px = u64::from(width) * u64::from(height);
        if px == 0 || px > 4096 * 4096 || rgba.len() as u64 != px * 4 {
            return Err(CaptureError::Failed);
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }
}
impl Drop for Frame {
    fn drop(&mut self) {
        self.rgba.fill(0)
    }
}

#[derive(Clone)]
pub struct Cancel {
    flag: Arc<AtomicBool>,
    expires: Instant,
}
impl Cancel {
    pub fn new(expires: Instant) -> Self {
        Self {
            flag: Arc::new(AtomicBool::new(false)),
            expires,
        }
    }
    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::Acquire) || Instant::now() >= self.expires
    }
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::Release)
    }
}
impl Default for Cancel {
    fn default() -> Self {
        Self::new(Instant::now() + Duration::from_secs(90))
    }
}

#[derive(Clone)]
pub struct Word {
    pub text: String,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub confidence: f32,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Task {
    ContactForm {
        full_name: String,
        email: String,
        topic: String,
    },
    Terminal {
        command: String,
        explanation: String,
    },
    Table {
        cells: Vec<Vec<String>>,
        warning: bool,
    },
    Reply {
        draft: String,
    },
    Text {
        content: String,
        truncated: bool,
    },
    Unknown {
        reason: String,
    },
}
#[derive(Clone, Debug, Serialize)]
pub struct Review {
    pub task: Task,
    pub evidence: String,
    pub score: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fault {
    Denied,
    Unsupported,
    Unavailable,
    MacUnavailable(MacCaptureStage),
    Cancelled,
    Failed,
    Model,
    Timeout,
}
impl From<CaptureError> for Fault {
    fn from(e: CaptureError) -> Self {
        match e {
            CaptureError::Denied => Self::Denied,
            CaptureError::Unsupported => Self::Unsupported,
            CaptureError::Unavailable => Self::Unavailable,
            CaptureError::MacUnavailable(stage) => Self::MacUnavailable(stage),
            CaptureError::Cancelled => Self::Cancelled,
            CaptureError::Failed => Self::Failed,
        }
    }
}

#[derive(Clone, Copy, Default, Debug, Serialize)]
pub struct Times {
    pub capture: u64,
    /// Subset of capture spent negotiating and selecting the source.
    pub picker: Option<u64>,
    pub ocr: u64,
    pub routing: u64,
    pub action: u64,
    pub render: u64,
    pub total: u64,
}
pub fn millis(dt: Duration) -> u64 {
    dt.as_nanos().div_ceil(1_000_000) as u64
}
#[derive(Clone)]
pub struct Job {
    pub id: u64,
    pub cancel: Cancel,
    pub start: Instant,
}
impl Job {
    pub fn elapsed(&self) -> u64 {
        millis(self.start.elapsed())
    }
}

#[derive(Clone, Deserialize, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Edit {
    Terminal,
    Text { content: String },
    Reply { draft: String },
    Table { cells: Vec<Vec<String>> },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Clipboard,
    Save(PathBuf),
}
#[derive(Debug, PartialEq, Eq)]
pub enum Rejection {
    Expired,
    Invalid,
    Busy,
    Changed,
    Cancelled,
    Io,
}
pub struct Ticket {
    id: u64,
    seq: u64,
    revision: u64,
    payload: String,
    target: Target,
}
impl Ticket {
    pub fn payload(&self) -> &str {
        &self.payload
    }
    pub fn target(&self) -> &Target {
        &self.target
    }
}

#[derive(Default)]
pub struct Session {
    generation: u64,
    current: Option<Job>,
    result: Option<Review>,
    fallback: Option<Task>,
    timings: Option<Times>,
    shown: Option<Instant>,
    sequence: u64,
    pending: Option<u64>,
    revision: u64,
}
impl Session {
    pub fn begin(&mut self, now: Instant) -> Job {
        self.clear();
        self.generation += 1;
        let job = Job {
            id: self.generation,
            cancel: Cancel::new(now + Duration::from_secs(120)),
            start: now,
        };
        self.current = Some(job.clone());
        job
    }
    pub fn clear(&mut self) {
        if let Some(job) = self.current.take() {
            job.cancel.cancel()
        }
        self.result = None;
        self.fallback = None;
        self.shown = None;
        self.timings = None;
        self.pending = None;
        self.revision = 0;
    }
    pub fn id(&self) -> Option<u64> {
        self.current.as_ref().map(|job| job.id)
    }
    pub fn live(&self, id: u64, now: Instant) -> bool {
        self.current.as_ref().is_some_and(|job| {
            job.id == id && now < job.cancel.expires && !job.cancel.is_cancelled()
        })
    }
    pub fn finish(&mut self, id: u64, now: Instant, result: Review, times: Times) -> bool {
        if !self.live(id, now) || self.result.is_some() {
            return false;
        }
        self.result = Some(result);
        self.timings = Some(times);
        true
    }
    /// Keep unmatched text in the active Rust session until explicitly requested.
    pub fn finish_capture(
        &mut self,
        id: u64,
        now: Instant,
        result: Review,
        times: Times,
        words: &[Word],
    ) -> Option<bool> {
        let unmatched = matches!(result.task, Task::Unknown { .. });
        if !self.finish(id, now, result, times) {
            return None;
        }
        if unmatched {
            self.fallback = tasks::preview_text(words);
        }
        Some(self.fallback.is_some())
    }

    pub fn reveal_text(&mut self, id: u64, now: Instant) -> Option<Review> {
        if !self.live(id, now) || self.shown.is_none() {
            return None;
        }
        let review = Review {
            task: self.fallback.take()?,
            evidence: "Local OCR · Check for mistakes and sensitive information".into(),
            score: 0,
        };
        self.result = Some(review.clone());
        Some(review)
    }

    pub fn presented(&mut self, id: u64, now: Instant) -> Option<Times> {
        if !self.live(id, now) {
            return None;
        }
        let t = self.timings.as_mut()?;
        if self.shown.is_none() {
            self.shown = Some(now);
            t.total = millis(now - self.current.as_ref()?.start);
            t.render = t
                .total
                .saturating_sub(t.capture + t.ocr + t.routing + t.action);
        }
        Some(*t)
    }
    pub fn edit(
        &mut self,
        id: u64,
        now: Instant,
        revision: u64,
        edit: Edit,
    ) -> Result<(), Rejection> {
        if !self.live(id, now) || revision <= self.revision {
            return Err(Rejection::Expired);
        }
        let task = &mut self.result.as_mut().ok_or(Rejection::Invalid)?.task;
        self.pending = None;
        match (task, edit) {
            (Task::Text { content, .. }, Edit::Text { content: value })
                if value.len() <= 4096 && safe_text(&value) =>
            {
                *content = value
            }
            (Task::Reply { draft }, Edit::Reply { draft: d })
                if d.len() <= 2048 && safe_text(&d) =>
            {
                *draft = d
            }
            (Task::Table { cells, .. }, Edit::Table { cells: c })
                if cells.len() == c.len()
                    && cells.iter().zip(&c).all(|(a, b)| {
                        a.len() == b.len() && b.iter().all(|s| s.len() <= 256 && safe_text(s))
                    }) =>
            {
                *cells = c
            }
            _ => return Err(Rejection::Invalid),
        }
        self.revision = revision;
        Ok(())
    }
    pub fn prepare(
        &mut self,
        id: u64,
        now: Instant,
        revision: u64,
        target: Target,
    ) -> Result<Ticket, Rejection> {
        if !self.live(id, now) || self.shown.is_none() || self.revision != revision {
            return Err(Rejection::Expired);
        }
        if self.pending.is_some() {
            return Err(Rejection::Busy);
        }
        let task = &self.result.as_ref().ok_or(Rejection::Invalid)?.task;
        let payload = match (task, &target) {
            (Task::Terminal { command, .. }, Target::Clipboard) => command.clone(),
            (Task::Text { content, .. }, Target::Clipboard) => content.clone(),
            (Task::Reply { draft }, Target::Clipboard) => draft.clone(),
            (Task::Table { cells, .. }, Target::Clipboard) => tasks::tsv(cells),
            (Task::Table { cells, .. }, Target::Save(path))
                if path.is_absolute() && path.extension().is_some_and(|s| s == "tsv") =>
            {
                tasks::tsv(cells)
            }
            _ => return Err(Rejection::Invalid),
        };
        if payload.trim().is_empty() || payload.len() > 4096 || !safe_text(&payload) {
            return Err(Rejection::Invalid);
        }
        self.sequence += 1;
        self.pending = Some(self.sequence);
        Ok(Ticket {
            id,
            seq: self.sequence,
            revision,
            payload,
            target,
        })
    }
    /// Only call from a Rust-owned consent dialog. No approval token is exposed over IPC.
    pub fn complete(
        &mut self,
        ticket: Ticket,
        now: Instant,
        approved: bool,
        write: impl FnOnce(&Target, &str) -> Result<(), Rejection>,
    ) -> Result<(u64, u64), Rejection> {
        if !self.live(ticket.id, now)
            || self.revision != ticket.revision
            || self.pending != Some(ticket.seq)
        {
            return Err(Rejection::Changed);
        }
        self.pending = None;
        if !approved {
            return Err(Rejection::Cancelled);
        }
        let start = self.current.as_ref().ok_or(Rejection::Changed)?.start;
        let visible = self.timings.ok_or(Rejection::Changed)?.total;
        write(&ticket.target, &ticket.payload)?;
        Ok((
            millis(now - start).saturating_sub(visible),
            self.current.as_ref().ok_or(Rejection::Expired)?.elapsed(),
        ))
    }
}
fn safe_text(s: &str) -> bool {
    !s.chars().any(|c| {
        (c.is_control() && !matches!(c, '\n' | '\t' | '\r'))
            || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
    })
}
