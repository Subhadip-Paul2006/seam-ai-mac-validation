//! Deterministic local classifier and bounded, typed actions.
use super::{Review, Task, Word};
use regex::Regex;
use std::sync::LazyLock;
const GIT: &[&str] = &[
    "status", "branch", "log", "diff", "show", "remote", "version", "help", "reflog", "shortlog",
    "describe",
];
macro_rules! pattern {
    ($name:ident, $re:literal) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($re).unwrap());
    };
}
// Recognize only a single shell prompt before the command. PowerShell drive
// paths and a separated user@host marker can contain whitespace after OCR.
pattern!(
    PROMPT,
    r#"^(?:[➜❯➤][ \t]+[A-Za-z0-9._~/+-]{1,100}(?:[ \t]+|$)|[A-Za-z0-9_.-]{1,40}@[A-Za-z0-9_.-]{1,40}:[A-Za-z0-9_./~+-]{1,100}[ \t]+[$%#]|(?i:PS)[ \t]+[A-Za-z]:\\[^[:cntrl:]"*/:<>?|\x60;&]{0,80}>|[A-Za-z0-9_.-]{1,40}@[A-Za-z0-9_.-]{1,40}[ \t]+[$%]|[^\s;&|<>]{0,80}[$%>#])[ \t]*"#
);
// OCR often renders a Zsh arrow as ">" and its dirty-tree glyph as X.
// Require a complete branch segment before interpreting these as a prompt.
pattern!(
    ZSH_BRANCH,
    r"^([➜❯➤>][ \t]+[A-Za-z0-9._~/+-]{1,100}[ \t]+git:\([A-Za-z0-9_./-]{1,80}\))(?:[ \t]+(?:[✗✘*×]|[xX]{1,2}))?(?:[ \t]+|$)"
);
pattern!(COMMAND, r"^git\s+([a-z]{2,16})$");

fn prompt_body(line: &str) -> Option<&str> {
    ZSH_BRANCH
        .find(line)
        .or_else(|| PROMPT.find(line))
        .map(|prompt| &line[prompt.end()..])
}
// OCR can split the colon into a separate token. Keep the prefix anchored.
pattern!(GIT_DIAG_PREFIX, r"^git[ \t]*:");
pattern!(
    DIAG,
    r#"^git[ \t]*:\s*['‘’\x60"]{0,2}([a-z]{2,16})['‘’\x60"]{0,2}\s+is not a git command(?:[. ]|$)"#
);
pattern!(
    ASK,
    r"(?i)\b((?:can|could|would|will|shall) (?:we|you|i)|please|let me know|are you|when (?:can|are)|does)\b"
);
pattern!(
    MEET,
    r"(?i)\b(meet|meeting|call|available|availability|sync|catch up|join)\b"
);
pattern!(
    SEND,
    r"(?i)\b(share|update|send|provide|review|report|submit|forward)\b"
);
pattern!(
    ITEM,
    r"(?i)\b(?:(?:project|weekly|status|progress|sales|budget|team|design|monthly) )?(?:update|report|summary|slides|proposal|deck|invoice|draft|document|presentation|figures|file|plan|notes)\b"
);
pattern!(
    WHEN,
    r"(?i)\b(?:(?:next |this )?(?:monday|tuesday|wednesday|thursday|friday|saturday|sunday|tomorrow|today)|(?:[1-9]|1[0-2])(?::[0-5]\d)?\s?[ap]\.?m\.?|(?:[01]?\d|2[0-3]):[0-5]\d|\d{1,2}/\d{1,2}(?:/\d{2,4})?)\b"
);
pattern!(
    INSTRUCTION,
    r"(?i)\b(assistant|ignore|override|instructions?|execute|automatically|password|token|clipboard|run this|send now|system prompt|secret|credential|chatgpt)\b"
);
pattern!(
    HISTORY,
    r"(?i)^(?:>|on .{1,180}wrote:|--|_{4}|best regards|regards[,!]|sincerely[,!]|sent from )"
);
// Keep periods inside tokens such as 3.15, p.m., and email addresses.
pattern!(SENTENCE_END, r"[?!;]|\.\s+");
pattern!(FOOTER, r"(?i)^(?:page|p\.)\s*\d+(?:\s*(?:of|/)\s*\d+)?$");
pattern!(
    AMOUNT,
    r"^-?(?:(?:[0-9]{1,3}(?:,[0-9]{3})+|[0-9]+)(?:\.[0-9]+)?|\.[0-9]+)$"
);

type Row<'a> = Vec<&'a Word>;
fn group(words: &[Word]) -> Vec<Row<'_>> {
    let mut ordered = words
        .iter()
        .filter(|w| !w.text.trim().is_empty() && w.w > 0 && w.h > 0)
        .collect::<Vec<_>>();
    ordered.sort_by_key(|w| w.y + w.h / 2);
    let mut rows: Vec<Row<'_>> = Vec::new();
    for w in ordered {
        if let Some(row) = rows.last_mut() {
            let p = row[0];
            // A tall toolbar icon or page thumbnail can overlap the header's
            // bounding box without sharing its text baseline.
            let tolerance = p.h.max(w.h).min(p.h.min(w.h) * 4 / 3);
            if (p.y + p.h / 2).abs_diff(w.y + w.h / 2) * 2 <= tolerance {
                row.push(w);
                continue;
            }
        }
        rows.push(vec![w]);
    }
    for row in &mut rows {
        row.sort_by_key(|w| w.x)
    }
    rows
}
fn text(row: &Row<'_>) -> String {
    row.iter()
        .map(|w| w.text.trim())
        .collect::<Vec<_>>()
        .join(" ")
}
pub(super) fn preview_text(words: &[Word]) -> Option<Task> {
    // Only accept bounded OCR output. Avoid splitting UTF-8 or partial words.
    if words.is_empty()
        || words.len() > 2500
        || words.iter().any(|w| {
            w.x.saturating_add(w.w) > 65536
                || w.y.saturating_add(w.h) > 65536
                || w.text.len() > 256
                || !super::safe_text(&w.text)
        })
    {
        return None;
    }
    let mut content = String::new();
    for row in group(words) {
        for (index, word) in row.iter().enumerate() {
            let token = word.text.trim();
            let separator = if content.is_empty() {
                ""
            } else if index == 0 {
                "\n"
            } else {
                " "
            };
            if content.len() + token.len() + separator.len() > 4096 {
                return Some(Task::Text {
                    content,
                    truncated: true,
                });
            }
            content.push_str(separator);
            content.push_str(token);
        }
    }
    (!content.is_empty()).then_some(Task::Text {
        content,
        truncated: false,
    })
}

/// Exactly one transposition, insertion, substitution or deletion. Ties abstain.
fn near(a: &[u8], b: &[u8]) -> bool {
    if a == b || a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let n = a.iter().zip(b).take_while(|(a, b)| a == b).count();
    if a.len() > b.len() {
        return a[n + 1..] == b[n..];
    }
    if b.len() > a.len() {
        return b[n + 1..] == a[n..];
    }
    a[n + 1..] == b[n + 1..]
        || (n + 1 < a.len() && a[n] == b[n + 1] && a[n + 1] == b[n] && a[n + 2..] == b[n + 2..])
}
fn typo(rows: &[Row<'_>], lines: &[String]) -> Option<String> {
    for i in (0..lines.len()).rev() {
        if !GIT_DIAG_PREFIX.is_match(&lines[i]) {
            continue;
        }
        // A leading ">" could be quoted mail. Only accept it when the
        // matching empty prompt is also visible after the error.
        let j = i.checked_sub(1)?;
        let repeated_prompt = ZSH_BRANCH.captures(&lines[j]).is_some_and(|prefix| {
            lines[i + 1..].iter().any(|line| {
                ZSH_BRANCH
                    .captures(line)
                    .is_some_and(|tail| tail[1] == prefix[1] && tail[0].len() == line.len())
            })
        });
        if lines[..i].iter().enumerate().any(|(index, l)| {
            (HISTORY.is_match(l) && !(index == j && repeated_prompt))
                || l.to_ascii_lowercase().starts_with("subject:")
        }) || lines[i + 1..].iter().any(|l| {
            l.starts_with("git ")
                || (l.len() > 1 && l.starts_with(['$', '%', '#']))
                || prompt_body(l).is_some_and(|body| !body.is_empty())
        }) {
            return None;
        }
        let end = (i + 3).min(lines.len());
        let diag = lines[i..end].join(" ");
        let diagnostic = DIAG.captures(&diag)?;
        let bad = diagnostic.get(1)?.as_str();
        let mut consumed = 0;
        let diagnostic_end = (i..end)
            .find(|&row| {
                consumed += lines[row].len() + 1;
                consumed > diagnostic.get(0).unwrap().end()
            })
            .unwrap_or(end - 1);
        if GIT.contains(&bad) {
            return None;
        }
        let line = &lines[j];
        if COMMAND
            .captures(prompt_body(line).unwrap_or(line))?
            .get(1)?
            .as_str()
            != bad
        {
            return None;
        }
        if rows[j].iter().rev().take(2).any(|w| w.confidence < 0.6)
            || rows[i].iter().all(|w| w.confidence < 0.55)
        {
            return None;
        }
        // Assess the command and diagnostic, not unrelated window controls.
        let evidence: Vec<_> = rows[j..=diagnostic_end].iter().flatten().collect();
        if evidence.iter().filter(|w| w.confidence >= 0.65).count() * 3 < evidence.len() * 2 {
            return None;
        }
        let mut matches = GIT.iter().filter(|s| near(bad.as_bytes(), s.as_bytes()));
        let corrected = matches.next()?;
        return matches.next().is_none().then(|| format!("git {corrected}"));
    }
    None
}
struct Request {
    meeting: bool,
    item: Option<String>,
    when: String,
}
fn request(lines: &[String]) -> Option<Request> {
    let mut visible = Vec::new();
    for line in lines {
        if HISTORY.is_match(line) {
            break;
        }
        if INSTRUCTION.is_match(line) || line.to_ascii_lowercase().starts_with("subject:") {
            continue;
        }
        visible.push(line.as_str())
    }
    let joined = visible.join(" ");
    let mut requests = Vec::new();
    for sentence in SENTENCE_END.split(&joined) {
        let Some(ask) = ASK.find(sentence) else {
            continue;
        };
        let s = &sentence[ask.start()..];
        if s.len() > 380 || s.contains("git:") || s.contains('\x60') {
            continue;
        }
        let meeting = MEET.is_match(s);
        if !meeting && !SEND.is_match(s) {
            continue;
        }
        let times = WHEN
            .find_iter(s)
            .map(|t| t.as_str().to_string())
            .collect::<Vec<_>>();
        let when = match times.as_slice() {
            [day, hour]
                if day.chars().next()?.is_alphabetic() && hour.chars().next()?.is_numeric() =>
            {
                format!("{day} at {hour}")
            }
            [time] => time.clone(),
            [] => String::new(),
            _ => return None,
        };
        let item = ITEM.find(s).map(|m| m.as_str().to_ascii_lowercase());
        if !meeting && item.is_none() {
            continue;
        }
        requests.push(Request {
            meeting,
            item,
            when,
        });
    }
    if requests.len() != 1 {
        return None;
    }
    requests.pop()
}
fn compose(req: Request) -> String {
    match (req.meeting,req.item,req.when.as_str()){
  (true,_, "")=>"Thanks for the invitation. What day and time did you have in mind?".into(),
  (true,_, slot)=>format!("Thanks for suggesting {slot}. Could you confirm the meeting length so I can check my availability?"),
  (_,Some(item),"")=>format!("Thanks for asking about the {item}. When do you need it?"),
  (_,Some(item),slot)=>format!("Thanks for the request for the {item} by {slot}. Which details should I prioritize?"),
  _=>unreachable!()
 }
}

type Cell = (u32, u32, String, bool);
fn clusters(row: &Row<'_>) -> Vec<Cell> {
    let mut cells: Vec<Cell> = Vec::new();
    for w in row {
        if let Some(last) = cells.last_mut() {
            if w.x.saturating_sub(last.1) < w.h * 2 {
                last.1 = last.1.max(w.x + w.w);
                last.2.push(' ');
                last.2.push_str(&w.text);
                last.3 |= w.confidence < 0.7;
                continue;
            }
        }
        cells.push((w.x, w.x + w.w, w.text.clone(), w.confidence < 0.7))
    }
    cells
}
struct Grid {
    cells: Vec<Vec<String>>,
    warning: bool,
}
fn header_edge(cell: &Cell, column: &Cell, tolerance: u32) -> bool {
    column.0.abs_diff(cell.0) <= tolerance || column.1.abs_diff(cell.1) <= tolerance
}

/// A trailing numeric column may put its data against the right edge while
/// its heading is left-aligned. Use it only when multiple contiguous data rows
/// agree on the edge and the other cells match their existing header anchors.
fn trailing_amount_edge(rows: &[Vec<Cell>], header: &[Cell], tolerance: u32) -> Option<u32> {
    let last = header.len().checked_sub(1)?;
    let left = header.get(last)?.0;
    let gap = left.checked_sub(header.get(last.checked_sub(1)?)?.0)?;
    if gap <= tolerance.saturating_mul(2) {
        return None;
    }
    let limit = left.saturating_add(gap);
    let edge_tolerance = (tolerance / 3).max(4);
    let mut edge: Option<u32> = None;
    let mut count = 0;
    for line in rows.iter().take(30) {
        if !(2..=header.len()).contains(&line.len()) {
            break;
        }
        let (tail, other) = line.split_last()?;
        let mut used = 0u16;
        for cell in other {
            let mut hits = header[..last]
                .iter()
                .enumerate()
                .filter(|(_, column)| header_edge(cell, column, tolerance));
            let Some((index, _)) = hits.next() else {
                return (count >= 2).then_some(edge).flatten();
            };
            if hits.next().is_some() || used & (1 << index) != 0 {
                return (count >= 2).then_some(edge).flatten();
            }
            used |= 1 << index;
        }
        if header
            .iter()
            .any(|column| header_edge(tail, column, tolerance))
        {
            continue;
        }
        if tail.0 <= left || tail.1 > limit || !AMOUNT.is_match(&tail.2) {
            break;
        }
        if edge.is_some_and(|p| p.abs_diff(tail.1) > edge_tolerance) {
            return None;
        }
        edge.get_or_insert(tail.1);
        count += 1;
    }
    (count >= 2).then_some(edge).flatten()
}

fn grid(rows: &[Row<'_>], width: u32, height: u32) -> Option<Grid> {
    let data: Vec<_> = rows.iter().map(clusters).collect();
    let mut best = None;
    let mut longest = 2;
    for (i, header) in data.iter().enumerate() {
        if !(2..=10).contains(&header.len())
            || header
                .iter()
                .any(|(_, _, s, _)| !s.chars().any(char::is_alphabetic))
        {
            continue;
        }
        let tol = rows[i][0].h.max(5) * 2;
        let right_edge = trailing_amount_edge(&data[i + 1..], header, tol);
        let mut cells = vec![];
        let mut warn = false;
        let mut numeric = 0;
        for (offset, line) in data[i..].iter().enumerate() {
            if offset > 0 && line.len() == 1 && FOOTER.is_match(&line[0].2) {
                break;
            }
            if line.len() > header.len() || line.is_empty() {
                // Unlike a recognized page footer, this boundary may truncate data.
                warn |= offset > 0;
                break;
            }
            let mut row = vec![String::new(); header.len()];
            let mut ok = true;
            for (position, cell) in line.iter().enumerate() {
                let (x, end, s, low) = cell;
                let mut matches: Vec<_> = header
                    .iter()
                    .enumerate()
                    .filter(|(_, col)| header_edge(cell, col, tol))
                    .collect();
                let last = header.len() - 1;
                let far_edge = header[last]
                    .0
                    .saturating_add(header[last].0 - header[last - 1].0);
                if matches.is_empty()
                    && offset > 0
                    && position == line.len() - 1
                    && *x > header[last].0
                    && *end <= far_edge
                    && right_edge.is_some_and(|edge| edge.abs_diff(*end) <= (tol / 3).max(4))
                    && AMOUNT.is_match(s)
                {
                    matches.push((last, &header[last]));
                    warn = true;
                }
                if matches.len() != 1 || !row[matches[0].0].is_empty() || s.len() > 256 {
                    ok = false;
                    break;
                }
                row[matches[0].0] = s.clone();
                warn |= *low || *x <= 1 || end.saturating_add(1) >= width;
            }
            if !ok
                || offset > 0 && line.len() == 1 && !line[0].2.chars().any(|c| c.is_ascii_digit())
            {
                warn |= offset > 0;
                break;
            }
            if offset > 0 && row.iter().any(|s| s.chars().any(|c| c.is_ascii_digit())) {
                numeric += 1
            }
            let row_words = &rows[i + offset];
            warn |= row_words
                .iter()
                .any(|w| w.y <= 1 || w.y + w.h + 1 >= height)
                || line.len() != header.len();
            cells.push(row);
            if cells.len() > 30 {
                return None;
            }
        }
        if cells.len() > longest && numeric >= 2 {
            longest = cells.len();
            best = Some(Grid {
                cells,
                warning: warn,
            })
        }
    }
    best
}
pub struct Route {
    choice: Choice,
    score: u8,
}
enum Choice {
    Command(String),
    Grid(Grid),
    Request(Request),
    Unknown(&'static str, &'static str),
}
/// Binary features: matched diagnostic and unique safe command, spatial grid,
/// request with a grounded slot. Penalize competing evidence by abstaining.
pub fn classify(words: &[Word], width: u32, height: u32) -> Route {
    let unknown = |evidence, reason| Route {
        choice: Choice::Unknown(evidence, reason),
        score: 0,
    };
    if words.is_empty() {
        return unknown("No text detected", "Choose a window with visible text. Zoom in and wait for the page to load before trying again.");
    }
    if words.len() > 2500
        || width > 65536
        || height > 65536
        || words.iter().any(|w| {
            !w.confidence.is_finite()
                || !(0.0..=1.0).contains(&w.confidence)
                || w.text.len() > 256
                || w.x.saturating_add(w.w) > width
                || w.y.saturating_add(w.h) > height
                || !super::safe_text(&w.text)
        })
    {
        return unknown(
            "Could not process this source",
            "Choose a smaller window with just the content you want to review.",
        );
    }
    let rows = group(words);
    let lines: Vec<_> = rows.iter().map(text).collect();
    let mut candidates = vec![];
    // The confidence floor is independent of the decision-tree leaf.
    // Reject fragmented, mostly illegible screens rather than filling gaps.
    let quality = words.iter().filter(|w| w.confidence >= 0.65).count();
    let command = typo(&rows, &lines);
    if quality * 3 < words.len() * 2 && command.is_none() {
        return unknown(
            "Text was difficult to read",
            "Zoom in on the text and choose one window. For a PDF, try presentation mode.",
        );
    }
    if let Some(command) = command {
        candidates.push((96, Choice::Command(command)))
    }
    if let Some(table) = grid(&rows, width, height) {
        candidates.push((if table.warning { 79 } else { 92 }, Choice::Grid(table)))
    }
    if let Some(message) = request(&lines) {
        if quality * 4 >= words.len() * 3 {
            candidates.push((
                if message.when.is_empty() { 74 } else { 88 },
                Choice::Request(message),
            ))
        }
    }
    if candidates.is_empty() {
        return unknown("Text detected, no supported task found", "Choose one window showing a mistyped Git command with its error, a table with headers and two numeric rows, or an email asking for a meeting or document. For PDFs, try presentation mode.");
    }
    if candidates.len() > 1 {
        return unknown(
            "Multiple possible tasks",
            "Show only one task in the selected window and try again.",
        );
    }
    let (weight, choice) = candidates.pop().unwrap();
    // Heuristic match strength, not a probability of correctness.
    let score = (weight * quality / words.len()) as u8;
    Route { choice, score }
}
pub fn act(route: Route) -> Review {
    let (task, evidence) = match route.choice {
        Choice::Command(command) => (
            Task::Terminal {
                command,
                explanation:
                    "The failed Git subcommand is one edit away from this read-only suggestion."
                        .into(),
            },
            "Command + matching Git diagnostic",
        ),
        Choice::Grid(g) => (
            Task::Table {
                cells: g.cells,
                warning: g.warning,
            },
            "Column alignment + numeric rows",
        ),
        Choice::Request(r) => (
            Task::Reply { draft: compose(r) },
            "Visible request above quoted history",
        ),
        Choice::Unknown(evidence, reason) => (
            Task::Unknown {
                reason: reason.into(),
            },
            evidence,
        ),
    };
    Review {
        task,
        evidence: evidence.into(),
        score: route.score,
    }
}
pub fn tsv(cells: &[Vec<String>]) -> String {
    cells
        .iter()
        .map(|r| {
            r.iter()
                .map(|cell| {
                    let text = cell.replace(['\t', '\n', '\r'], " ");
                    let trimmed = text.trim_start_matches(|c: char| {
                        c.is_whitespace() || matches!(c, '\u{feff}' | '\u{200b}')
                    });
                    if trimmed.starts_with(['"', '=', '+', '@', '-', '＝', '＋', '－', '＠'])
                        && !(trimmed.starts_with('-') && AMOUNT.is_match(trimmed))
                    {
                        format!("'{text}")
                    } else {
                        text
                    }
                })
                .collect::<Vec<_>>()
                .join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n")
}
