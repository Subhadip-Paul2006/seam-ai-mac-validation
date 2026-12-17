//! Deterministic local classifier and bounded, typed actions.
use super::{Review, Task, Word};
use regex::Regex;
use std::sync::LazyLock;
const KNOWN_GIT: &[&str] = &[
    "add",
    "am",
    "annotate",
    "apply",
    "archive",
    "bisect",
    "blame",
    "branch",
    "bugreport",
    "bundle",
    "cat-file",
    "check-attr",
    "check-ignore",
    "checkout",
    "checkout-index",
    "cherry",
    "cherry-pick",
    "clean",
    "clone",
    "commit",
    "commit-tree",
    "config",
    "count-objects",
    "credential",
    "describe",
    "diagnose",
    "diff",
    "diff-files",
    "diff-index",
    "diff-tree",
    "difftool",
    "fast-export",
    "fast-import",
    "fetch",
    "fmt-merge-msg",
    "for-each-ref",
    "format-patch",
    "fsck",
    "gc",
    "grep",
    "hash-object",
    "help",
    "init",
    "interpret-trailers",
    "log",
    "ls-files",
    "ls-remote",
    "ls-tree",
    "maintenance",
    "merge",
    "merge-base",
    "merge-tree",
    "mergetool",
    "mv",
    "name-rev",
    "notes",
    "pack-refs",
    "prune",
    "pull",
    "push",
    "range-diff",
    "rebase",
    "reflog",
    "remote",
    "repack",
    "replace",
    "request-pull",
    "rerere",
    "reset",
    "restore",
    "rev-list",
    "rev-parse",
    "revert",
    "rm",
    "scalar",
    "send-email",
    "shortlog",
    "show",
    "show-branch",
    "show-ref",
    "sparse-checkout",
    "stage",
    "stash",
    "status",
    "submodule",
    "switch",
    "symbolic-ref",
    "tag",
    "update-index",
    "update-ref",
    "verify-commit",
    "verify-tag",
    "version",
    "whatchanged",
    "worktree",
];
macro_rules! pattern {
    ($name:ident, $re:literal) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($re).unwrap());
    };
}
// Recognize only a single shell prompt before the command. PowerShell and CMD
// drive paths and a separated user@host marker can contain whitespace after OCR.
pattern!(
    PROMPT,
    r#"^(?:[➜❯➤][ \t]+[A-Za-z0-9._~/+-]{1,100}(?:[ \t]+|$)|[A-Za-z0-9_.-]{1,40}@[A-Za-z0-9_.-]{1,40}:[A-Za-z0-9_./~+-]{1,100}[ \t]+[$%#]|(?:(?i:PS)[ \t]+)?[A-Za-z]:\\[^[:cntrl:]"*/:<>?|\x60;&]{0,80}>|[A-Za-z0-9_.-]{1,40}@[A-Za-z0-9_.-]{1,40}[ \t]+[$%]|[^\s;&|<>]{0,80}[$%>#])[ \t]*"#
);
// OCR often renders a Zsh arrow as ">" and its dirty-tree glyph as X.
// Require a complete branch segment before interpreting these as a prompt.
pattern!(
    ZSH_BRANCH,
    r"^([➜❯➤>][ \t]+[A-Za-z0-9._~/+-]{1,100}[ \t]+git:\([A-Za-z0-9_./-]{1,80}\))(?:[ \t]+(?:[✗✘*×]|[xX]{1,2}))?(?:[ \t]+|$)"
);
pattern!(
    COMMAND,
    r"^git(?:\.exe)?\s+([a-z][a-z0-9-]{1,23})(?:\s+(.{1,120}))?$"
);

fn prompt_body(line: &str) -> Option<&str> {
    ZSH_BRANCH
        .find(line)
        .or_else(|| PROMPT.find(line))
        .map(|prompt| &line[prompt.end()..])
}
// OCR can split the colon into a separate token. Keep the prefix anchored.
pattern!(GIT_DIAG_PREFIX, r"^git(?:\.exe)?[ \t]*:");
pattern!(
    DIAG,
    r#"^git(?:\.exe)?[ \t]*:\s*['‘’\x60"]{0,2}([a-z][a-z0-9-]{1,23})['‘’\x60"]{0,2}\s+is not a git command(?:[. ]|$)"#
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
fn safe_git_args(option: Option<&str>) -> bool {
    let Some(raw) = option else {
        return true;
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 120 {
        return false;
    }
    if trimmed.chars().any(|c| {
        c.is_control()
            || matches!(
                c,
                ';' | '&' | '|' | '<' | '>' | '`' | '$' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
            )
    }) {
        return false;
    }
    trimmed.split_whitespace().all(|tok| {
        if tok == "#" || tok.starts_with('#') {
            return false;
        }
        let key = tok.split('=').next().unwrap_or(tok);
        !key.eq_ignore_ascii_case("--token")
            && !key.eq_ignore_ascii_case("--password")
            && !key.eq_ignore_ascii_case("--secret")
            && !key.eq_ignore_ascii_case("--credential")
            && !key.eq_ignore_ascii_case("--api-key")
    })
}

fn similar_command_hint(lines: &[String]) -> Option<&str> {
    let mut non_empty = lines.iter().map(|l| l.trim()).filter(|l| !l.is_empty());
    let heading = non_empty.next()?;
    if !heading
        .trim_end_matches(':')
        .eq_ignore_ascii_case("the most similar command is")
    {
        return None;
    }
    let candidate = non_empty.next()?;
    if candidate.split_whitespace().count() != 1 {
        return None;
    }
    KNOWN_GIT.contains(&candidate).then_some(candidate)
}

fn format_git(name: &str, option: Option<&str>) -> String {
    match option.map(str::trim).filter(|s| !s.is_empty()) {
        Some(suffix) => format!("git {name} {suffix}"),
        None => format!("git {name}"),
    }
}

fn resolve_git(bad: &str, option: Option<&str>, hint: Option<&str>) -> Option<String> {
    if KNOWN_GIT.contains(&bad) || !safe_git_args(option) {
        return None;
    }
    let mut candidates = KNOWN_GIT
        .iter()
        .copied()
        .filter(|name| near(bad.as_bytes(), name.as_bytes()));
    let name = match (candidates.next(), candidates.next()) {
        (Some(name), None) => name,
        _ => hint.filter(|&h| h != bad && KNOWN_GIT.contains(&h))?,
    };
    Some(format_git(name, option))
}

fn row_is_chrome(row: &Row<'_>) -> bool {
    row.iter().all(|w| w.confidence < 0.55)
}

fn quality_counts<'a>(words: impl IntoIterator<Item = &'a Word>) -> (usize, usize) {
    let mut good = 0;
    let mut total = 0;
    for w in words {
        total += 1;
        if w.confidence >= 0.65 {
            good += 1;
        }
    }
    (good, total)
}

/// A Windows integrated-terminal command reread. All other full-frame words
/// retain their original evidence, so this cannot remove a competing task.
pub struct VscodeGitReread {
    pub bounds: [u32; 4],
    pub fresh_bounds: [u32; 4],
    fresh_path: usize,
    gutter: usize,
    toolbar_glyph: Option<usize>,
    caret: Option<usize>,
    command: Vec<usize>,
}

fn word_index(words: &[Word], target: &Word) -> Option<usize> {
    words.iter().position(|word| std::ptr::eq(word, target))
}

fn windows_path_prompt(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 4
        && bytes[0].is_ascii_alphabetic()
        && bytes[1..3] == *b":\\"
        && path.ends_with('>')
        && prompt_body(path) == Some("")
}
fn plain_windows_prompt(row: &[&Word]) -> Option<usize> {
    let first = row.first()?;
    let offset = usize::from(first.text.eq_ignore_ascii_case("PS"));
    windows_path_prompt(&row.get(offset)?.text).then_some(offset)
}
fn narrow_caret(caret: &Word, path: &Word, char_height: u32) -> bool {
    caret.w <= char_height + 3
        && caret.h >= path.h + 4
        && caret.x >= path.x.saturating_add(path.w)
        && caret.x.saturating_sub(path.x.saturating_add(path.w)) <= 2 * char_height
}
fn known_caret(s: &str) -> bool {
    matches!(s, "[]" | "[|" | "|]" | "[" | "]" | "|")
}

/// Locate a genuine PowerShell prompt preceded by a separate VS Code gutter
/// mark, plus an adjacent Git diagnostic naming the same mistyped command.
/// No guess is made for a cropped, quoted, mismatched, or later command.
pub fn vscode_git_reread(
    words: &[Word],
    width: u32,
    height: u32,
    vscode_owner: bool,
) -> Option<VscodeGitReread> {
    if !vscode_owner {
        return None;
    }
    let rows = group(words);
    let lines: Vec<_> = rows.iter().map(text).collect();
    let i = lines.iter().rposition(|s| GIT_DIAG_PREFIX.is_match(s))?;
    let j = i.checked_sub(1)?;
    let row = &rows[j];
    let mark = *row.first()?;
    let ps = *row.get(1)?;
    if !matches!(mark.text.as_str(), "@" | "\u{25cb}" | "\u{25cf}")
        || !ps.text.eq_ignore_ascii_case("PS")
        || ps.confidence < 0.75
        || !(7..=24).contains(&ps.h)
        || mark.w > ps.h + 3
        || mark.h > ps.h + 4
        || !(2..=ps.h.saturating_mul(2))
            .contains(&ps.x.saturating_sub(mark.x.saturating_add(mark.w)))
    {
        return None;
    }
    let rest = row[1..].to_vec();
    let offset = plain_windows_prompt(&rest)?;
    if offset != 1 {
        return None;
    }
    let line = text(&rest);
    let body = prompt_body(&line)?;
    let command = COMMAND.captures(body)?;
    let diag = lines[i..(i + 3).min(lines.len())].join(" ");
    if DIAG.captures(&diag)?.get(1)?.as_str() != command.get(1)?.as_str()
        || !safe_git_args(command.get(2).map(|m| m.as_str()))
    {
        return None;
    }
    // The lightbulb and distant editor icons can merge into the empty
    // prompt's OCR row. Bind it by path-column alignment, not the first word.
    // Do not interpret a dubious cursor until its own pixel reread proves it.
    let path_column = row.get(2)?.x;
    let mut fresh = None;
    for tail in &rows[i + 1..] {
        let Some((index, path)) = tail.iter().enumerate().find(|(_, word)| {
            word.x.abs_diff(path_column) <= 2 * ps.h && windows_path_prompt(&word.text)
        }) else {
            continue;
        };
        let marker = tail.get(index.checked_sub(1)?)?;
        if marker.x.abs_diff(ps.x) > 3 * ps.h
            || !matches!(
                marker.text.to_ascii_lowercase().as_str(),
                "ps" | "qs" | "qps"
            )
            || fresh.is_some()
        {
            return None;
        }
        let caret = match &tail[index + 1..] {
            [] => None,
            [cursor] if narrow_caret(cursor, path, ps.h) => Some(*cursor),
            _ => return None,
        };
        let left = ps.x.saturating_sub(3);
        let top = path
            .y
            .saturating_sub(5)
            .min(caret.map_or(path.y, |w| w.y.saturating_sub(2)));
        let last = caret.unwrap_or(path);
        let right = last.x.saturating_add(last.w).saturating_add(14).min(width);
        let bottom = path
            .y
            .saturating_add(path.h)
            .max(last.y.saturating_add(last.h))
            .saturating_add(3)
            .min(height);
        let w = right.checked_sub(left)?;
        let h = bottom.checked_sub(top)?;
        if !(48..=1350).contains(&w) || !(15..=51).contains(&h) {
            return None;
        }
        fresh = Some(([left, top, w, h], word_index(words, path)?, caret));
    }
    let (fresh_bounds, fresh_path, caret) = fresh?;
    let caret = match caret {
        Some(cursor) => Some(word_index(words, cursor)?),
        None => None,
    };
    // The selected window must belong to Code, and recognizable nearby
    // panel tabs must corroborate this selector. Remove only its chevron.
    let toolbar_glyph = rows[..j].iter().enumerate().rev().find_map(|(k, r)| {
        let icon = r.first()?;
        if icon.text != ">"
            || !(12..=6 * ps.h).contains(&ps.y.saturating_sub(icon.y))
            || icon.x >= ps.x
            || ps.x - icon.x > 6 * ps.h
        {
            return None;
        }
        let label = r.get(if r.get(1)?.text == "\\" { 2 } else { 1 })?;
        if label.text != "Terminal" || label.x.abs_diff(ps.x) > 4 * ps.h {
            return None;
        }
        // Active underline and nearby icons can split one visual tab strip
        // into two OCR rows. Align labels by their own centers, not row membership.
        let mut nearby: Vec<_> = rows[..k]
            .iter()
            .flatten()
            .copied()
            .filter(|w| {
                let dy = icon.y.saturating_sub(w.y);
                (5..=7 * ps.h).contains(&dy)
                    && w.x >= icon.x.saturating_sub(8 * ps.h)
                    && w.x <= ps.x.saturating_add(34 * ps.h)
            })
            .collect();
        nearby.sort_by_key(|w| w.x);
        let panel = nearby.iter().enumerate().any(|(start, anchor)| {
            let mut remaining = ["Problems", "Output", "Terminal", "Ports"].into_iter();
            let mut next = remaining.next();
            let y = anchor.y + anchor.h / 2;
            for word in &nearby[start..] {
                let token = word.text.trim_matches(|c: char| !c.is_ascii_alphabetic());
                if y.abs_diff(word.y + word.h / 2) <= (ps.h / 2).max(3) && next == Some(token) {
                    next = remaining.next();
                }
            }
            next.is_none()
        });
        panel.then(|| word_index(words, icon)).flatten()
    });
    let command_words = &row[3..];
    if command_words.len() < 2
        || body
            .split_whitespace()
            .ne(command_words.iter().map(|w| w.text.as_str()))
    {
        return None;
    }
    let prompt_path = row.get(2)?;
    let left = command_words.first()?.x.saturating_sub(7).max(
        prompt_path
            .x
            .saturating_add(prompt_path.w)
            .saturating_add(1),
    );
    let top = command_words.iter().map(|w| w.y).min()?.saturating_sub(7);
    let right = command_words
        .iter()
        .map(|w| w.x.saturating_add(w.w))
        .max()?
        .saturating_add(20)
        .min(width);
    let bottom = command_words
        .iter()
        .map(|w| w.y.saturating_add(w.h))
        .max()?
        .saturating_add(3)
        .min(height);
    let w = right.checked_sub(left)?;
    let h = bottom.checked_sub(top)?;
    if !(32..=1350).contains(&w) || !(15..=51).contains(&h) {
        return None;
    }
    Some(VscodeGitReread {
        bounds: [left, top, w, h],
        fresh_bounds,
        fresh_path,
        gutter: word_index(words, mark)?,
        toolbar_glyph,
        caret,
        command: command_words
            .iter()
            .map(|word| word_index(words, word))
            .collect::<Option<_>>()?,
    })
}

impl VscodeGitReread {
    /// Bounds to independently verify a single ambiguous trailing glyph as a
    /// cursor. Only the already-validated empty-prompt candidate is eligible.
    pub fn ambiguous_cursor_search(&self, original: &[Word]) -> Option<([u32; 4], u32)> {
        let cursor = original.get(self.caret?)?;
        let path = original.get(self.fresh_path)?;
        if known_caret(&cursor.text) {
            return None;
        }
        let [left, top, width, height] = self.fresh_bounds;
        let x = cursor
            .x
            .saturating_sub(3)
            .max(path.x.saturating_add(path.w).saturating_add(2));
        let right = left + width;
        Some(([x, top, right.checked_sub(x)?, height], path.h))
    }

    /// Improve confidence only for identical decoded command tokens. Never
    /// remove or replace a visible argument with a different OCR reading.
    pub fn reconcile(
        &self,
        original: &[Word],
        reread: &[Word],
        fresh: &[Word],
    ) -> Option<Vec<Word>> {
        self.reconcile_with_verified_cursor(original, reread, fresh, false)
    }

    /// The optional flag is supplied only by the Windows native pixel path
    /// after it verifies the original single trailing glyph as a solid cursor.
    pub fn reconcile_with_verified_cursor(
        &self,
        original: &[Word],
        reread: &[Word],
        fresh: &[Word],
        verified_solid_cursor: bool,
    ) -> Option<Vec<Word>> {
        let fresh_rows = group(fresh);
        let [fresh] = fresh_rows.as_slice() else {
            return None;
        };
        if !fresh.first()?.text.eq_ignore_ascii_case("PS")
            || plain_windows_prompt(fresh)? != 1
            || !fresh[1]
                .text
                .eq_ignore_ascii_case(&original.get(self.fresh_path)?.text)
        {
            return None;
        }
        let original_caret = self.caret.and_then(|index| original.get(index));
        match &fresh[2..] {
            [] => {}
            [cursor]
                if narrow_caret(cursor, fresh[1], fresh[0].h)
                    && (known_caret(&cursor.text)
                        || original_caret.is_some_and(|word| known_caret(&word.text))
                        || (verified_solid_cursor && original_caret.is_some())) => {}
            _ => return None,
        }
        let rows = group(reread);
        let [row] = rows.as_slice() else {
            return None;
        };
        let reread_command = row.as_slice();
        if reread_command.len() != self.command.len() {
            return None;
        }
        let mut fixed = original.to_vec();
        for (&index, word) in self.command.iter().zip(reread_command) {
            let initial = fixed.get_mut(index)?;
            if initial.text != word.text || word.confidence < 0.6 {
                return None;
            }
            initial.confidence = initial.confidence.max(word.confidence);
        }
        Some(
            fixed
                .into_iter()
                .enumerate()
                .filter_map(|(index, word)| {
                    (index != self.gutter
                        && Some(index) != self.caret
                        && Some(index) != self.toolbar_glyph)
                        .then_some(word)
                })
                .collect(),
        )
    }
}

fn typo(rows: &[Row<'_>], lines: &[String]) -> Option<(String, usize, usize)> {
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
        if rows[..i]
            .iter()
            .zip(&lines[..i])
            .enumerate()
            .any(|(index, (row, line))| {
                !row_is_chrome(row)
                    && ((HISTORY.is_match(line) && !(index == j && repeated_prompt))
                        || line.to_ascii_lowercase().starts_with("subject:"))
            })
            || lines[i + 1..].iter().any(|l| {
                l.starts_with("git ")
                    || (l.len() > 1 && l.starts_with(['$', '%', '#']))
                    || prompt_body(l).is_some_and(|body| !body.is_empty())
            })
        {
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
        if KNOWN_GIT.contains(&bad) {
            return None;
        }
        let line = &lines[j];
        let command = COMMAND.captures(prompt_body(line).unwrap_or(line))?;
        if command.get(1)?.as_str() != bad {
            return None;
        }
        let option = command.get(2).map(|m| m.as_str());
        // Include the typo itself even when a trailing option is present.
        let evidence_words = 2 + option.map_or(0, |s| s.split_whitespace().count());
        if rows[j]
            .iter()
            .rev()
            .take(evidence_words)
            .any(|w| w.confidence < 0.6)
            || rows[i].iter().all(|w| w.confidence < 0.55)
        {
            return None;
        }
        // Assess the command and diagnostic, not unrelated window controls.
        let (good, total) = quality_counts(rows[j..=diagnostic_end].iter().flatten().copied());
        if good * 3 < total * 2 {
            return None;
        }
        let hint = similar_command_hint(&lines[diagnostic_end + 1..]);
        return resolve_git(bad, option, hint).map(|cmd| (cmd, good, total));
    }
    None
}
struct Request {
    meeting: bool,
    item: Option<String>,
    when: String,
}
fn request(rows: &[Row<'_>], lines: &[String]) -> Option<(Request, usize, usize)> {
    let mut visible = Vec::new();
    let mut good = 0;
    let mut total = 0;
    for (row, line) in rows.iter().zip(lines) {
        if row_is_chrome(row) {
            continue;
        }
        if HISTORY.is_match(line) {
            break;
        }
        if INSTRUCTION.is_match(line) || line.to_ascii_lowercase().starts_with("subject:") {
            continue;
        }
        let (row_good, row_total) = quality_counts(row.iter().copied());
        good += row_good;
        total += row_total;
        visible.push(line.as_str())
    }
    if total == 0 || good * 4 < total * 3 {
        return None;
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
    requests.pop().map(|req| (req, good, total))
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

fn grid(rows: &[Row<'_>], width: u32, height: u32) -> Option<(Grid, usize, usize)> {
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
            let (good, total) = quality_counts(rows[i..i + cells.len()].iter().flatten().copied());
            if total > 0 && good * 3 >= total * 2 {
                longest = cells.len();
                best = Some((
                    Grid {
                        cells,
                        warning: warn,
                    },
                    good,
                    total,
                ));
            }
        }
    }
    best
}
// Route only an explicitly labeled, bounded contact block. Do not guess from
// unrelated screen text or extract passwords, tokens, or arbitrary form fields.
pattern!(CONTACT_NAME, r"^[\p{L}][\p{L}\p{M} .'-]{1,63}$");
pattern!(
    CONTACT_EMAIL,
    r"^[A-Za-z0-9][A-Za-z0-9._+-]{0,63}@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+$"
);
pattern!(CONTACT_TOPIC, r"^[\p{L}\p{N}][\p{L}\p{M}\p{N} .'-]{1,63}$");

fn contact(rows: &[Row<'_>], lines: &[String]) -> Option<(Choice, usize, usize)> {
    let mut headings = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.eq_ignore_ascii_case("contact form data"));
    let (start, _) = headings.next()?;
    if headings.next().is_some() {
        return None;
    }
    let (mut name, mut email, mut topic) = (None, None, None);
    for (i, line) in lines.iter().enumerate().skip(start + 1).take(4) {
        let Some((label, value)) = line.split_once(':') else {
            continue;
        };
        let (field, regex) = match label.trim().to_ascii_lowercase().as_str() {
            "full name" => (&mut name, &*CONTACT_NAME),
            "email" => (&mut email, &*CONTACT_EMAIL),
            "topic" => (&mut topic, &*CONTACT_TOPIC),
            _ => continue,
        };
        let value = value.trim();
        if field.is_some()
            || value.len() > 96
            || !regex.is_match(value)
            || rows[i].iter().any(|w| w.confidence < 0.75)
        {
            return None;
        }
        *field = Some(value.to_owned());
    }
    if rows[start].iter().any(|w| w.confidence < 0.75) {
        return None;
    }
    Some((Choice::Contact(name?, email?, topic?), 1, 1))
}

pub struct Route {
    choice: Choice,
    score: u8,
}
impl Route {
    pub fn is_unknown(&self) -> bool {
        matches!(self.choice, Choice::Unknown(..))
    }
    pub fn is_terminal(&self) -> bool {
        matches!(self.choice, Choice::Command(_))
    }
}
enum Choice {
    Command(String),
    Grid(Grid),
    Request(Request),
    Contact(String, String, String),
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
    if let Some((command, good, total)) = typo(&rows, &lines) {
        candidates.push((96, Choice::Command(command), good, total))
    }
    if let Some((table, good, total)) = grid(&rows, width, height) {
        candidates.push((
            if table.warning { 79 } else { 92 },
            Choice::Grid(table),
            good,
            total,
        ))
    }
    if let Some((message, good, total)) = request(&rows, &lines) {
        candidates.push((
            if message.when.is_empty() { 74 } else { 88 },
            Choice::Request(message),
            good,
            total,
        ))
    }
    if let Some((form, good, total)) = contact(&rows, &lines) {
        candidates.push((91, form, good, total));
    }
    if candidates.is_empty() {
        let quality = words.iter().filter(|w| w.confidence >= 0.65).count();
        if quality * 3 < words.len() * 2 {
            return unknown(
                "Text was difficult to read",
                "Zoom in on the text and choose one window. For a PDF, try presentation mode.",
            );
        }
        return unknown("Text detected, no supported task found", "Choose one window showing a mistyped Git command with its error, a table with headers and two numeric rows, or an email asking for a meeting or document. For PDFs, try presentation mode.");
    }
    if candidates.len() > 1 {
        return unknown(
            "Multiple possible tasks",
            "Show only one task in the selected window and try again.",
        );
    }
    let (weight, choice, good, total) = candidates.pop().unwrap();
    // Heuristic match strength, not a probability of correctness.
    let score = (weight * good / total.max(1)) as u8;
    Route { choice, score }
}
pub fn act(route: Route) -> Review {
    let (task, evidence) = match route.choice {
        Choice::Command(command) => (
            Task::Terminal {
                command,
                explanation: "The failed Git subcommand matches this suggested command.".into(),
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
        Choice::Contact(full_name, email, topic) => (
            Task::ContactForm {
                full_name,
                email,
                topic,
            },
            "Labeled contact data read on device",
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
