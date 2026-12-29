//! Editing operations on document text, implemented as pure
//! text-in/text-out functions so they test headless. Offsets are in
//! characters (GtkTextIter offsets are characters too, so the app
//! converts nothing).
//!
//! Policy lives in the app: which lines are visible (folds), the
//! hoist floor, and the insert anchors. This module is the
//! mechanics, transcribed from the reference application's editing
//! semantics.

/// The result of an edit: the new text and the new caret (in chars).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditResult {
    pub text: String,
    pub caret: usize,
}

use crate::item::ItemKind;

struct Lines {
    chars: Vec<char>,
    /// Char index where each line starts, plus a one-past-end sentinel.
    starts: Vec<usize>,
}

impl Lines {
    fn new(text: &str) -> Self {
        let chars: Vec<char> = text.chars().collect();
        let mut starts = vec![0];
        for (i, &c) in chars.iter().enumerate() {
            if c == '\n' {
                starts.push(i + 1);
            }
        }
        starts.push(chars.len() + 1);
        Lines { chars, starts }
    }

    fn line_count(&self) -> usize {
        self.starts.len() - 1
    }

    /// The char range [start, end) of a line, excluding its newline.
    fn range(&self, line: usize) -> (usize, usize) {
        let start = self.starts[line];
        let end = (self.starts[line + 1] - 1).min(self.chars.len());
        (start, end)
    }

    fn line(&self, line: usize) -> String {
        let (s, e) = self.range(line);
        self.chars[s..e].iter().collect()
    }

    fn depth(&self, line: usize) -> i64 {
        let (s, _) = self.range(line);
        self.chars[s..].iter().take_while(|&&c| c == '\t').count() as i64
    }

    /// The caret's line and the char offset within that line.
    fn locate(&self, caret: usize) -> (usize, usize) {
        for line in 0..self.line_count() {
            let (s, e) = self.range(line);
            let end_with_nl = if e < self.chars.len() { e + 1 } else { e };
            if caret >= s && caret <= end_with_nl {
                return (line, caret - s);
            }
        }
        let last = self.line_count() - 1;
        (last, self.range(last).1)
    }

    fn join(&self) -> String {
        self.chars.iter().collect()
    }
}

fn tabs(n: i64) -> String {
    "\t".repeat(n.max(0) as usize)
}

/// The task-marker lead of a line's content: 2 chars for a dash
/// task, 0 otherwise. Only the dash form autoformats and continues,
/// exactly like the reference editor.
fn marker_lead(content: &str) -> usize {
    if content.starts_with("- ") { 2 } else { 0 }
}

/// Enter. `anchor_depth` is the depth of the next displayed line
/// after the caret's line, as the app computes it from fold state
/// (None when there is none); it implements the reference depth
/// formula, so Enter at the end of an expanded parent inserts the
/// first child and Enter at a leaf or collapsed parent inserts a
/// sibling after the branch.
///
/// Rules, in the reference order:
/// - an empty item exits the list: Enter dedents it one level (an
///   empty top-level line just takes a plain newline).
/// - caret at or before the marker lead of a non-empty item: a new
///   empty item inserts ABOVE, at the same depth; the caret stays
///   on the original item.
/// - caret exactly after the lead of a bare `- ` item (autoformat
///   on): the marker strips in place and the item becomes an empty
///   note; nothing is inserted.
/// - caret at the end of a project line: a child task opens under
///   the project.
/// - everything else splits at the caret: the tail becomes a new
///   item below, prefixed with the dash when the current line has
///   one and the tail lacks it, at the formula depth.
pub fn smart_enter(
    text: &str,
    caret: usize,
    autoformat: bool,
    anchor_depth: Option<i64>,
) -> Option<EditResult> {
    let lines = Lines::new(text);
    if lines.line_count() == 0 {
        return None;
    }
    let (line_no, caret_in_line) = lines.locate(caret);
    let depth = lines.depth(line_no);
    let line_text = lines.line(line_no);
    let content_off = line_text.chars().take_while(|&c| c == '\t').count();
    let content = &line_text[content_off..];
    let lead = if autoformat { marker_lead(content) } else { 0 };
    let (s, e) = lines.range(line_no);

    // An empty item exits the list: Enter dedents it one level.
    if content.is_empty() && depth > 0 {
        let text = shift_lines(text, line_no, line_no, -1, 0)?;
        return Some(EditResult {
            caret: s + (depth as usize) - 1,
            text,
        });
    }

    // Strip the bare marker: caret exactly after "- " on a bare
    // dash item (autoformat only).
    if autoformat && lead == 2 && caret_in_line == content_off + lead && content.trim_end() == "-" {
        let mut chars = lines.chars.clone();
        chars.drain(s + content_off..e);
        return Some(EditResult {
            text: chars.iter().collect(),
            caret: s + content_off,
        });
    }

    // New empty item above: caret at or before the marker lead of a
    // non-empty item.
    if caret_in_line <= content_off + lead && !content.is_empty() {
        let inserted: Vec<char> = format!("{}\n", tabs(depth)).chars().collect();
        let len = inserted.len();
        let mut chars = lines.chars.clone();
        chars.splice(s..s, inserted);
        return Some(EditResult {
            text: chars.iter().collect(),
            caret: caret + len,
        });
    }

    // Enter at the end of a project line opens a child task.
    if content.ends_with(':') && caret_in_line == line_text.chars().count() {
        let child_depth = depth + 1;
        let inserted: Vec<char> = format!("\n{}- ", tabs(child_depth)).chars().collect();
        let len = inserted.len();
        let mut chars = lines.chars.clone();
        chars.splice(e..e, inserted);
        return Some(EditResult {
            text: chars.iter().collect(),
            caret: e + len,
        });
    }

    // Split at the caret. The tail (with its tags) MOVES to the new
    // item; a dash task continues the list, a note or project does
    // not.
    let new_depth = depth.max(anchor_depth.unwrap_or(depth));
    let tail: String = line_text.chars().skip(caret_in_line).collect();
    let dash = lead == 2 && !tail.starts_with("- ");
    let new_line = format!(
        "{}{}{}",
        tabs(new_depth),
        if dash { "- " } else { "" },
        tail
    );
    let mut chars = lines.chars.clone();
    // The tail leaves the original line...
    chars.drain(s + caret_in_line..e);
    // ...and rides below it as the new item.
    let inserted: Vec<char> = format!("\n{new_line}").chars().collect();
    let at = s + caret_in_line;
    chars.splice(at..at, inserted);
    let caret = at
        + 1
        + if dash {
            new_depth as usize + 2
        } else {
            new_depth as usize
        };
    Some(EditResult {
        text: chars.iter().collect(),
        caret,
    })
}

/// Shift a range of lines by `delta` tab stops, floored at `floor`.
/// Returns None when nothing changed (the caller treats that as
/// "cannot move further").
pub fn shift_lines(
    text: &str,
    first_line: usize,
    last_line: usize,
    delta: i64,
    floor: i64,
) -> Option<String> {
    let mut lines = Lines::new(text);
    if first_line > last_line || last_line >= lines.line_count() {
        return None;
    }
    let mut changed = false;
    for line in first_line..=last_line {
        let depth = lines.depth(line);
        let new_depth = (depth + delta).max(floor);
        if new_depth == depth {
            continue;
        }
        changed = true;
        let (s, e) = lines.range(line);
        let content_start = lines.chars[s..e]
            .iter()
            .position(|&c| c != '\t')
            .map(|p| s + p)
            .unwrap_or(e);
        let new_tabs: Vec<char> = tabs(new_depth).chars().collect();
        let old_len = content_start - s;
        let _ = old_len;
        lines
            .chars
            .splice(content_start..content_start, new_tabs.clone());
        // The old tabs between s and content_start go away.
        let removed = content_start - s;
        lines.chars.drain(s..content_start);
        let shift = new_tabs.len() as i64 - removed as i64;
        let _ = old_len;
        if shift != 0 {
            for st in lines.starts.iter_mut().skip(line + 1) {
                *st = (*st as i64 + shift) as usize;
            }
        }
    }
    if !changed {
        return None;
    }
    Some(lines.join())
}

/// The last line of item `line`'s subtree, inclusive.
pub fn subtree_end(text: &str, line: usize) -> usize {
    let lines = Lines::new(text);
    if line >= lines.line_count() {
        return line;
    }
    let depth = lines.depth(line);
    let mut last = line;
    for i in line + 1..lines.line_count() {
        if lines.depth(i) <= depth {
            break;
        }
        last = i;
    }
    last
}

/// The first line of the outermost ancestor of `line`.
pub fn branch_start(text: &str, line: usize) -> usize {
    let lines = Lines::new(text);
    let mut cur = line;
    loop {
        let depth = lines.depth(cur);
        let parent = (0..cur).rev().find(|&i| lines.depth(i) < depth);
        match parent {
            Some(p) => cur = p,
            None => return cur,
        }
    }
}

/// Move the block of lines so it lands immediately before line
/// `insert_before` (an original index outside the block). All other
/// lines keep their order, and the newline structure survives.
pub fn move_block(
    text: &str,
    first_line: usize,
    last_line: usize,
    insert_before: usize,
) -> Option<String> {
    let lines = Lines::new(text);
    if first_line > last_line || last_line >= lines.line_count() {
        return None;
    }
    if (first_line..=last_line + 1).contains(&insert_before) {
        return None;
    }
    let mut parts: Vec<Vec<char>> = Vec::new();
    let mut block_tail: Option<usize> = None;
    for i in 0..lines.line_count() {
        if i == insert_before {
            block_tail = Some(parts.len() + (last_line - first_line));
            push_block(&mut parts, &lines, first_line, last_line);
        }
        if i < first_line || i > last_line {
            let (s, e) = lines.range(i);
            let end_with_nl = (e + 1).min(lines.chars.len());
            parts.push(lines.chars[s..end_with_nl].to_vec());
        }
    }
    if insert_before >= lines.line_count() {
        // A canonical document ends without a newline, so the kept
        // tail can end bare; the block needs one as its separator or
        // the two glue into a single line.
        if lines.chars.last() != Some(&'\n') {
            parts.push(vec!['\n']);
        }
        push_block(&mut parts, &lines, first_line, last_line);
    } else if let Some(t) = block_tail
        && parts[t].last() != Some(&'\n')
    {
        // The block landed mid-document and its last line was the
        // document's bare final line; whatever now follows it needs
        // the separator just as much.
        parts[t].push('\n');
    }
    let mut out: String = parts.into_iter().flatten().collect();
    // Adding a separator made a trailing newline redundant; the
    // result keeps the source's trailing-newline state.
    if lines.chars.last() != Some(&'\n') && out.ends_with('\n') {
        out.pop();
    }
    Some(out)
}

fn push_block(parts: &mut Vec<Vec<char>>, lines: &Lines, first: usize, last: usize) {
    for l in first..=last {
        parts.push(line_chars(lines, l));
        // Every line except the block's last carries its newline
        // inside the block; the last one gets one when more lines
        // follow in the parts list (joined at the end).
        if l == last {
            // The newline between the block and what follows is
            // supplied by the next pushed line via join; nothing to
            // add here because lines() below re-joins with the
            // stored newlines.
        }
    }
}

fn line_chars(lines: &Lines, line: usize) -> Vec<char> {
    let (s, e) = lines.range(line);
    let end_with_nl = (e + 1).min(lines.chars.len());
    lines.chars[s..end_with_nl].to_vec()
}

/// Toggle `@done` on one line. Present (any value): the tag is
/// removed entirely, including the single space before it. Absent:
/// ` @done` or ` @done(stamp)` is appended at the end of the line.
pub fn toggle_done(text: &str, line: usize, stamp: Option<&str>) -> Option<String> {
    let lines = Lines::new(text);
    if line >= lines.line_count() {
        return None;
    }
    let target = lines.line(line);
    let bytes = target.as_bytes();
    let mut found: Option<(usize, usize)> = None; // (tag_start, tag_end) bytes
    for i in 0..bytes.len() {
        if bytes[i] == b'@' && (i == 0 || bytes[i - 1] == b' ' || bytes[i - 1] == b'\t') {
            let rest = &target[i + 1..];
            if !rest.starts_with("done") {
                continue;
            }
            let after = &rest[4..];
            // A longer word ("donely") is not the tag.
            if after
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric() || c == '-' || c == '_')
            {
                continue;
            }
            let mut end = i + 5;
            if after.starts_with('(')
                && let Some(close) = after.find(')')
            {
                end = i + 5 + close + 1;
            }
            found = Some((i, end));
            break;
        }
    }
    let new_line = match found {
        Some((at, end)) => {
            let start = if at > 0 && (bytes[at - 1] == b' ' || bytes[at - 1] == b'\t') {
                at - 1
            } else {
                at
            };
            format!("{}{}", &target[..start], &target[end..])
        }
        None => {
            let stamp_part = stamp.map(|s| format!("({s})")).unwrap_or_default();
            let joiner = if target.is_empty() || target.ends_with(' ') || target.ends_with('\t') {
                ""
            } else {
                " "
            };
            format!("{target}{joiner}@done{stamp_part}")
        }
    };
    let (s, e) = lines.range(line);
    let mut chars = lines.chars.clone();
    let new_chars: Vec<char> = new_line.chars().collect();
    chars.splice(s..e, new_chars);
    Some(chars.iter().collect())
}

/// Duplicate a block of lines directly below itself.
pub fn duplicate_block(text: &str, first_line: usize, last_line: usize) -> Option<String> {
    let mut lines = Lines::new(text);
    if first_line > last_line || last_line >= lines.line_count() {
        return None;
    }
    let (_, e_last) = lines.range(last_line);
    let insert_at = (e_last + 1).min(lines.chars.len());
    let (s, _) = lines.range(first_line);
    let mut block: Vec<char> = lines.chars[s..insert_at].to_vec();
    if !block.is_empty() && block.last() != Some(&'\n') {
        // The document's final line carries no newline; the copy
        // needs one as its separator or the two glue into one line.
        block.insert(0, '\n');
    }
    lines.chars.splice(insert_at..insert_at, block);
    Some(lines.join())
}

/// Group a block under a fresh empty parent: the parent lands as the
/// previous sibling of the first line, at the first line's depth,
/// and the block shifts one level deeper. Returns the new text and
/// the parent line's index.
pub fn group_lines(text: &str, first_line: usize, last_line: usize) -> Option<(String, usize)> {
    let mut lines = Lines::new(text);
    if first_line > last_line || last_line >= lines.line_count() {
        return None;
    }
    let depth = lines.depth(first_line);
    let at = lines.range(first_line).0;
    let parent: Vec<char> = format!("{}\n", tabs(depth)).chars().collect();
    lines.chars.splice(at..at, parent);
    Some((
        shift_lines(&lines.join(), first_line + 1, last_line + 1, 1, 0)?,
        first_line,
    ))
}

/// Prepare pasted text for insertion at a depth: normalize line
/// endings, drop the trailing newline, and shift the whole block so
/// its first line lands at `target_depth`.
pub fn prepare_paste(clipboard: &str, target_depth: i64) -> String {
    let normalized = clipboard.replace("\r\n", "\n").replace('\r', "\n");
    let trimmed = normalized.strip_suffix('\n').unwrap_or(&normalized);
    if trimmed.is_empty() {
        return String::new();
    }
    let count = trimmed.split('\n').count();
    let first_depth = trimmed
        .split('\n')
        .next()
        .map(|l| l.chars().take_while(|&c| c == '\t').count() as i64)
        .unwrap_or(0);
    let delta = target_depth - first_depth;
    if delta == 0 {
        return trimmed.to_string();
    }
    shift_lines(trimmed, 0, count - 1, delta, 0).unwrap_or_else(|| trimmed.to_string())
}

/// Archive Done: find or create the `Archive:` project, collect the
/// topmost done items (done items with done ancestors ride along
/// inside their topmost ancestor), and move their whole subtrees to
/// the top of the archive project, structure preserved. Returns the
/// new text and the archive project's line index.
/// The byte offset where an item line's trailing tag run starts
/// (the line's body length, tabs included, tags excluded). The run
/// is the whitespace-joined tag sequence ending the line.
fn trailing_run_start(line: &str) -> usize {
    let all = crate::tags::scan(line);
    let Some(last) = all.last() else {
        return line.len();
    };
    if !line[last.end..].chars().all(char::is_whitespace) {
        return line.len();
    }
    let mut cut = last.start;
    for pair in all.windows(2).rev() {
        let (prev, cur) = (&pair[0], &pair[1]);
        if line[prev.end..cur.start].chars().all(char::is_whitespace) {
            cut = prev.start;
        } else {
            break;
        }
    }
    cut
}

/// Format As: convert the lines `first..=last` to `target` per the
/// reference transformation. The old type's syntax goes, the new
/// one lands, and the trailing tag run survives at the end: to a
/// task the colon drops and the marker is prepended; to a project
/// the marker drops and the colon lands before the tags; to a note
/// both go. Converting to the current type is a no-op; children and
/// indentation are untouched.
pub fn format_items(text: &str, first: usize, last: usize, target: ItemKind) -> Option<String> {
    let mut lines = Lines::new(text);
    if first > last || last >= lines.line_count() {
        return None;
    }
    let mut changed = false;
    for line in first..=last {
        let (s, e) = lines.range(line);
        let line_chars: String = lines.chars[s..e].iter().collect();
        let indent_n = line_chars.chars().take_while(|&c| c == '\t').count();
        let indent = &line_chars[..indent_n];
        let body_all = &line_chars[indent_n..];
        let cut = trailing_run_start(body_all);
        let body = body_all[..cut].trim_end();
        let run = &body_all[cut..];
        let is_task = body.starts_with("- ") || body.starts_with("+ ") || body.starts_with("* ");
        let is_project = !is_task && body.ends_with(':');
        let new_body = match target {
            ItemKind::Task => {
                if is_task {
                    None
                } else {
                    Some(format!("- {}", body.strip_suffix(':').unwrap_or(body)))
                }
            }
            ItemKind::Project => {
                if is_project {
                    None
                } else {
                    let stripped = body
                        .strip_prefix("- ")
                        .or_else(|| body.strip_prefix("+ "))
                        .or_else(|| body.strip_prefix("* "))
                        .unwrap_or(body);
                    Some(format!("{stripped}:"))
                }
            }
            ItemKind::Note => {
                if !is_task && !is_project {
                    None
                } else {
                    let stripped = body
                        .strip_prefix("- ")
                        .or_else(|| body.strip_prefix("+ "))
                        .or_else(|| body.strip_prefix("* "))
                        .unwrap_or(body);
                    Some(stripped.strip_suffix(':').unwrap_or(stripped).to_string())
                }
            }
        };
        let Some(new_body) = new_body else {
            continue;
        };
        changed = true;
        let joined = if run.is_empty() {
            format!("{indent}{new_body}")
        } else {
            format!("{indent}{new_body} {run}")
        };
        let new_chars: Vec<char> = joined.chars().collect();
        let width = e - s;
        lines.chars.splice(s..e, new_chars);
        let delta = joined.chars().count() as i64 - width as i64;
        if delta != 0 {
            for st in lines.starts.iter_mut().skip(line + 1) {
                *st = (*st as i64 + delta) as usize;
            }
        }
    }
    if changed { Some(lines.join()) } else { None }
}

/// Delete the item lines `first..=last` exactly: no blank-line
/// fixups, and any children keep their deeper indentation, which
/// re-parents them naturally. The caret lands on the line that now
/// occupies the range's position.
pub fn delete_items(text: &str, first: usize, last: usize) -> Option<(String, usize)> {
    let lines: Vec<&str> = text.split('\n').collect();
    if first > last || last >= lines.len() {
        return None;
    }
    let mut out: Vec<&str> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        if i < first || i > last {
            out.push(l);
        }
    }
    let caret = first.min(out.len().saturating_sub(1));
    Some((out.join("\n"), caret))
}

/// Move the item lines `first..=last` one displayed row at their
/// level: down past the next row at the first line's depth (landing
/// after its whole subtree), or up before the previous row's branch.
/// Deeper lines between are the block's own children and do not
/// stop the search. None at the document edges.
pub fn move_items(text: &str, first: usize, last: usize, down: bool) -> Option<String> {
    let lines = Lines::new(text);
    if first > last || last >= lines.line_count() {
        return None;
    }
    let depth = lines.depth(first);
    if down {
        let mut i = last + 1;
        while i < lines.line_count() && lines.depth(i) > depth {
            i += 1;
        }
        if i >= lines.line_count() {
            return None;
        }
        // The trailing newline artifact is not a row.
        {
            let (s, e) = lines.range(i);
            if i == lines.line_count() - 1 && s == e {
                return None;
            }
        }
        let insert_before = subtree_end(text, i) + 1;
        move_block(text, first, last, insert_before)
    } else {
        let mut i = first;
        loop {
            if i == 0 {
                return None;
            }
            i -= 1;
            if lines.depth(i) <= depth {
                break;
            }
        }
        let insert_before = branch_start(text, i);
        move_block(text, first, last, insert_before)
    }
}

pub fn archive_done(text: &str) -> Option<(String, usize)> {
    let lines: Vec<&str> = text.split('\n').collect();
    let has_done = |l: &str| crate::tags::scan(l).iter().any(|t| t.name == "done");
    let depth_of = |l: &str| l.chars().take_while(|&c| c == '\t').count();

    // Topmost done items: done items whose nearest shallower line is
    // not itself done (a done child rides along inside its parent),
    // and that no earlier selection already carries: a completed
    // descendant under an unfinished row inside a moved subtree must
    // not become a second archive root (#27).
    let mut moved: Vec<usize> = Vec::new();
    for i in 0..lines.len() {
        if !has_done(lines[i]) {
            continue;
        }
        // Only the last pushed root can span this line: roots are
        // disjoint and ascend with the scan, so checking the whole
        // list would be quadratic on done-heavy documents.
        if moved
            .last()
            .is_some_and(|&root| subtree_end(text, root) >= i)
        {
            continue;
        }
        let nearest_shallower = (0..i)
            .rev()
            .find(|&k| depth_of(lines[k]) < depth_of(lines[i]));
        if nearest_shallower.is_none_or(|p| !has_done(lines[p])) {
            moved.push(i);
        }
    }
    if moved.is_empty() {
        return None;
    }

    // The block: every moved item's full subtree, each line rebased
    // so the topmost item lands at the archive's child depth (a
    // fresh Archive: sits at top level, so its children indent one).
    let archive_line = lines
        .iter()
        .position(|l| l.trim_start_matches('\t').trim_end() == "Archive:");
    let child_indent = archive_line.map_or(1, |al| depth_of(lines[al]) + 1);
    let mut block_lines: Vec<usize> = Vec::new();
    let mut block: Vec<String> = Vec::new();
    for &i in &moved {
        let base = depth_of(lines[i]);
        let end = subtree_end(text, i);
        for (j, line) in lines.iter().enumerate().skip(i).take(end - i + 1) {
            block_lines.push(j);
            let d = depth_of(line);
            let indent = child_indent + d - base;
            block.push(format!(
                "{}{}",
                "\t".repeat(indent),
                line.trim_start_matches('\t')
            ));
        }
    }
    let block_set: std::collections::HashSet<usize> = block_lines.iter().copied().collect();

    let mut out_lines: Vec<String> = Vec::new();
    let mut inserted = false;
    for (i, line) in lines.iter().enumerate() {
        if block_set.contains(&i) {
            continue;
        }
        out_lines.push(line.to_string());
        if archive_line == Some(i) && !inserted {
            for b in &block {
                out_lines.push(b.clone());
            }
            inserted = true;
        }
    }
    if !inserted {
        out_lines.push("Archive:".to_string());
        for b in &block {
            out_lines.push(b.clone());
        }
    }
    let sel = out_lines.iter().position(|l| l == "Archive:").unwrap_or(0);
    Some((out_lines.join("\n"), sel))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "Project:\n\t- one\n\t- two @a\n\t- three\nNote line\n";

    fn pos(text: &str, needle: &str, extra: usize) -> usize {
        let chars: Vec<char> = text.chars().collect();
        let pat: Vec<char> = needle.chars().collect();
        for start in 0..chars.len() {
            if chars[start..].starts_with(&pat) {
                return start + extra;
            }
        }
        panic!("needle {needle:?} not found");
    }

    #[test]
    fn enter_after_a_task_continues_the_list() {
        let caret = pos(DOC, "- one", 5);
        let r = smart_enter(DOC, caret, true, Some(1)).unwrap();
        assert_eq!(
            r.text,
            "Project:\n\t- one\n\t- \n\t- two @a\n\t- three\nNote line\n"
        );
        assert_eq!(r.caret, r.text.find("\t- \n").unwrap() + 3);
    }

    #[test]
    fn enter_at_end_of_project_inserts_a_child_task() {
        let caret = pos(DOC, "Project:", 8);
        let r = smart_enter(DOC, caret, true, Some(1)).unwrap();
        // The spec's rule: a project continues with a child task.
        assert_eq!(r.text.find("Project:\n\t- \n\t- one"), Some(0));
        // The caret parks after the fresh marker.
        assert_eq!(r.caret, r.text.find("\t- \n\t- one").unwrap() + 3);
    }

    #[test]
    fn enter_on_an_empty_item_exits_the_list() {
        let text = "P:\n\t- one\n\t\n\t- two\n";
        let caret = pos(text, "\t\n\t- two", 1);
        let r = smart_enter(text, caret, true, Some(1)).unwrap();
        // The empty item dedents to the parent level.
        assert!(r.text.contains("- one\n\n\t- two"));
        assert_eq!(r.caret, r.text.find("\n\n\t- two").unwrap() + 1);
    }

    #[test]
    fn enter_at_end_of_a_note_inserts_a_note() {
        let caret = pos(DOC, "Note line", 9);
        let r = smart_enter(DOC, caret, true, Some(0)).unwrap();
        assert!(r.text.contains("Note line\n\n"));
    }

    #[test]
    fn enter_at_the_lead_inserts_an_empty_item_above() {
        let caret = pos(DOC, "- one", 0);
        let r = smart_enter(DOC, caret, true, None).unwrap();
        assert!(r.text.contains("\n\t\n\t- one"));
        assert_eq!(r.caret, caret + 2);
    }

    #[test]
    fn enter_after_the_bare_dash_strips_the_marker() {
        let text = "P:\n\t- \n\t- two\n";
        let caret = pos(text, "- ", 2);
        let r = smart_enter(text, caret, true, None).unwrap();
        assert_eq!(r.text, "P:\n\t\n\t- two\n");
        // The caret parks at the end of the emptied item.
        assert_eq!(r.caret, 4);
    }

    #[test]
    fn enter_splits_mid_content_with_tags_traveling() {
        let caret = pos(DOC, "- two @a", 5); // after "two"
        let r = smart_enter(DOC, caret, true, Some(1)).unwrap();
        assert!(r.text.contains("\t- two\n\t-  @a\n"));
    }

    #[test]
    fn shift_lines_moves_and_floors() {
        assert_eq!(
            shift_lines(DOC, 1, 2, 1, 0).unwrap(),
            "Project:\n\t\t- one\n\t\t- two @a\n\t- three\nNote line\n"
        );
        assert!(shift_lines(DOC, 1, 1, -1, 1).is_none());
    }

    #[test]
    fn toggle_done_adds_removes_and_replaces() {
        assert_eq!(toggle_done("\t- one", 0, None).unwrap(), "\t- one @done");
        assert_eq!(toggle_done("\t- one @done", 0, None).unwrap(), "\t- one");
        assert_eq!(
            toggle_done("\t- one", 0, Some("2026-10-12")).unwrap(),
            "\t- one @done(2026-10-12)"
        );
        // Present means remove, whatever the old value was; the
        // fresh stamp only applies when the tag is being set (the
        // all-have-else-set rule for selections lives in the app).
        assert_eq!(
            toggle_done("\t- one @done @a", 0, None).unwrap(),
            "\t- one @a"
        );
        assert_eq!(
            toggle_done("\t- donely", 0, Some("2026-10-12")).unwrap(),
            "\t- donely @done(2026-10-12)"
        );
    }

    #[test]
    fn duplicate_block_copies_below() {
        assert_eq!(
            duplicate_block(DOC, 1, 2).unwrap(),
            "Project:\n\t- one\n\t- two @a\n\t- one\n\t- two @a\n\t- three\nNote line\n"
        );
    }

    #[test]
    fn duplicating_the_final_line_without_a_trailing_newline_stays_two_lines() {
        assert_eq!(duplicate_block("- task", 0, 0).unwrap(), "- task\n- task");
        assert_eq!(
            duplicate_block("- a\n- b", 0, 1).unwrap(),
            "- a\n- b\n- a\n- b"
        );
        // A trailing newline in the source survives in the copy.
        assert_eq!(duplicate_block("- a\n", 0, 0).unwrap(), "- a\n- a\n");
        // The artifact line behind a trailing newline duplicates as
        // the no-op it always was: nothing to copy, nothing inserted.
        assert_eq!(duplicate_block("Note\n", 1, 1).unwrap(), "Note\n");
    }

    #[test]
    fn group_inserts_parent_and_shifts() {
        let (text, parent_line) = group_lines(DOC, 1, 2).unwrap();
        assert_eq!(parent_line, 1);
        assert_eq!(
            text,
            "Project:\n\t\n\t\t- one\n\t\t- two @a\n\t- three\nNote line\n"
        );
    }

    #[test]
    fn paste_shifts_to_the_target_depth() {
        assert_eq!(prepare_paste("- a\n\t- b\n", 1), "\t- a\n\t\t- b");
        assert_eq!(prepare_paste("\t- a\n", 0), "- a");
        assert_eq!(prepare_paste("- a\n- b\n", 0), "- a\n- b");
        assert_eq!(prepare_paste("\n", 0), "");
    }

    #[test]
    fn move_block_splices_without_duplicates() {
        let r = move_block(DOC, 3, 3, 1).unwrap();
        assert_eq!(r, "Project:\n\t- three\n\t- one\n\t- two @a\nNote line\n");
        let r = move_block(DOC, 1, 2, 5).unwrap();
        assert_eq!(r, "Project:\n\t- three\nNote line\n\t- one\n\t- two @a\n");
    }

    #[test]
    fn move_block_to_the_end_stays_line_separated() {
        // A canonical document ends without a newline; moving a block
        // after the last line must not glue the two together.
        let out = move_block("- first\n- second", 0, 0, 2).unwrap();
        assert_eq!(out, "- second\n- first");
        // The source's trailing-newline state survives the move.
        let out = move_block("- first\n- second\n", 0, 0, 3).unwrap();
        assert_eq!(out, "- second\n- first\n");
    }

    #[test]
    fn move_items_down_at_the_last_row_stays_well_formed() {
        let out = move_items("- a\n- b", 0, 0, true).unwrap();
        assert_eq!(out, "- b\n- a");
    }

    #[test]
    fn move_block_up_with_a_bare_final_line_stays_line_separated() {
        // The block's last line was the document's bare final line;
        // whatever follows it in the new order needs the separator.
        let out = move_block("- a\n- b", 1, 1, 0).unwrap();
        assert_eq!(out, "- b\n- a");
    }

    #[test]
    fn archive_moves_topmost_done_items_to_a_fresh_archive() {
        let text = "P:\n\t- a @done\n\t- b\nQ:\n\t- c @done(2026-01-01)\n\t\t- child of c @done\n";
        let (new_text, _sel) = archive_done(text).unwrap();
        // The archive project is appended at the end; topmost done
        // items (a, c) ride with their done children, indented one
        // level under the fresh top-level Archive:.
        assert!(new_text.contains("Archive:\n\t- a @done"));
        assert!(new_text.contains("\t- c @done(2026-01-01)"));
        // The done child rode along inside its parent: not duplicated.
        assert_eq!(new_text.matches("child of c").count(), 1);
        // The non-done item stayed put.
        assert!(new_text.contains("- b"));
    }

    #[test]
    fn archive_into_an_existing_project() {
        let text = "Archive:\n\t- old\nP:\n\t- done thing @done\n";
        let (new_text, _) = archive_done(text).unwrap();
        // The moved item lands at the top of the existing archive.
        let archive_pos = new_text.find("Archive:").unwrap();
        let done_pos = new_text.find("done thing").unwrap();
        let old_pos = new_text.find("old").unwrap();
        assert!(done_pos > archive_pos && done_pos < old_pos);
    }

    #[test]
    fn archive_with_nothing_done_is_none() {
        assert!(archive_done("P:\n\t- a\n").is_none());
    }

    #[test]
    fn archive_moves_a_completed_descendant_once() {
        // A done leaf under an unfinished note inside a moved
        // subtree rides along; it never becomes a second archive
        // root, and repeating the action changes nothing (#27).
        let src = "Active:\n\t- finished @done\n\t\tNote\n\t\t\t- child @done";
        let (once, _sel) = archive_done(src).unwrap();
        assert_eq!(once.matches("- child @done").count(), 1);
        assert!(once.contains("Archive:\n\t- finished @done"));
        let (twice, _) = archive_done(&once).unwrap();
        assert_eq!(twice, once);
    }

    #[test]
    fn subtree_and_branch_bounds() {
        let nested = "A:\n\tB:\n\t\t- x\n\t- y\n";
        assert_eq!(subtree_end(nested, 0), 3);
        assert_eq!(subtree_end(nested, 1), 2);
        assert_eq!(subtree_end(nested, 2), 2);
        assert_eq!(branch_start(nested, 2), 0);
    }

    #[test]
    fn format_as_task_drops_the_colon_keeps_the_tags() {
        let text = "Errands:\nErrands: @home\n- done @done\n";
        let out = format_items(text, 0, 1, ItemKind::Task).unwrap();
        assert!(out.contains("- Errands\n"));
        assert!(out.contains("- Errands @home\n"));
        // Already a task: untouched.
        assert!(out.contains("- done @done\n"));
    }

    #[test]
    fn format_as_project_lands_the_colon_before_the_tags() {
        let text = "- ship release @p(1)\npack bags\n* starred\n";
        let out = format_items(text, 0, 2, ItemKind::Project).unwrap();
        assert!(out.contains("ship release: @p(1)\n"));
        assert!(out.contains("pack bags:\n"));
        assert!(out.contains("starred:\n"));
    }

    #[test]
    fn format_as_note_strips_marker_and_colon() {
        let text = "Errands:\n- ship release @p(1)\n";
        let out = format_items(text, 0, 1, ItemKind::Note).unwrap();
        assert!(out.contains("Errands\n"));
        assert!(out.contains("ship release @p(1)\n"));
    }

    #[test]
    fn format_as_leaves_indent_and_children_alone() {
        let text = "Home:\n\tErrands:\n\t\t- milk\n";
        let out = format_items(text, 1, 1, ItemKind::Task).unwrap();
        assert_eq!(out, "Home:\n\t- Errands\n\t\t- milk\n");
    }

    #[test]
    fn delete_items_removes_exactly_the_range() {
        let text = "P:\n\t- a\n\t- b\n\t- c\nNote\n";
        // The surviving children keep their depth and re-parent.
        let (out, caret) = delete_items(text, 1, 1).unwrap();
        assert_eq!(out, "P:\n\t- b\n\t- c\nNote\n");
        assert_eq!(caret, 1);
        let (out, caret) = delete_items(text, 1, 2).unwrap();
        assert_eq!(out, "P:\n\t- c\nNote\n");
        assert_eq!(caret, 1);
    }

    #[test]
    fn move_items_passes_the_next_row_at_their_level() {
        let text = "- a\n\t- a child\n- b\n- c\n";
        // "a" (line 0) moves down past "b": the child stays behind
        // and re-parents under b.
        let out = move_items(text, 0, 0, true).unwrap();
        assert_eq!(out, "\t- a child\n- b\n- a\n- c\n");
        // "a" moves back up before b's branch start.
        let out = move_items(&out, 2, 2, false).unwrap();
        assert_eq!(out, "\t- a child\n- a\n- b\n- c\n");
    }

    #[test]
    fn move_items_is_none_at_the_edges() {
        let text = "- a\n- b\n";
        assert!(move_items(text, 0, 0, false).is_none());
        assert!(move_items(text, 1, 1, true).is_none());
    }
}
