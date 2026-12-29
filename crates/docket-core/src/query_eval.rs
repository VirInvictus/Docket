//! Query evaluation over a document.
//!
//! Results are item indices in document order. The failure
//! semantics are the spec's: a missing or unparseable value makes a
//! comparison false rather than erroring, an invalid regex matches
//! nothing, and an unparseable query is a parse-time error that the
//! caller reports while showing no results. Evaluation itself
//! cannot fail: every axis in the grammar is implemented.

use crate::dates;
use crate::document::Document;
use crate::item::ItemKind;
use crate::query::{AttrRef, Axis, Cmp, Node, Pred, Query, Rel, Slice, ValPart};

/// The running selection a step evaluates against. `Root` is the
/// whole document (or, when scoped, the focused subtree); a
/// count() path enters at its own item.
#[derive(Debug, Clone)]
enum Sel {
    Root,
    Items(Vec<usize>),
}

impl Query {
    /// Run the query against the whole document; results are item
    /// indices in document order.
    pub fn run(&self, doc: &Document) -> Vec<usize> {
        self.run_scoped_at(doc, None, dates::now())
    }

    /// Run with an explicit reference instant for relative-date
    /// keywords and durations; the refresh command passes a fresh
    /// one, tests pass fixed ones.
    pub fn run_at(&self, doc: &Document, now: i64) -> Vec<usize> {
        self.run_scoped_at(doc, None, now)
    }

    /// Run inside a focus or hoist scope: relative paths anchor at
    /// the focused item's subtree (the focused row included),
    /// absolute paths anchor at the document root. `None` means no
    /// scope: the whole document.
    pub fn run_scoped_at(&self, doc: &Document, focus: Option<usize>, now: i64) -> Vec<usize> {
        let mut items = eval_node(self.root(), doc, Sel::Root, focus, now);
        items.sort_unstable();
        items.dedup();
        items
    }
}

fn eval_node(node: &Node, doc: &Document, sel: Sel, focus: Option<usize>, now: i64) -> Vec<usize> {
    match node {
        Node::Path { steps, absolute } => {
            // A relative path in a scope anchors at the focused
            // item; an absolute path always starts at the root.
            let entry = match (sel, focus) {
                (Sel::Root, Some(f)) if !*absolute => {
                    Sel::Items(vec![f.min(doc.items.len().saturating_sub(1))])
                }
                (sel, _) => sel,
            };
            // Inside a scope the focused row itself belongs to the
            // universe, so the implicit first axis is
            // descendant-or-self.
            let scoped = focus.is_some();
            eval_steps(steps, doc, entry, *absolute, scoped, now)
        }
        Node::Union(l, r) => {
            let mut a = eval_node(l, doc, sel.clone(), focus, now);
            a.extend(eval_node(r, doc, sel, focus, now));
            a.sort_unstable();
            a.dedup();
            a
        }
        Node::Except(l, r) => {
            let a = eval_node(l, doc, sel.clone(), focus, now);
            let b = eval_node(r, doc, sel, focus, now);
            a.into_iter().filter(|i| !b.contains(i)).collect()
        }
        Node::Intersect(l, r) => {
            let a = eval_node(l, doc, sel.clone(), focus, now);
            let b = eval_node(r, doc, sel, focus, now);
            a.into_iter().filter(|i| b.contains(i)).collect()
        }
        Node::Group(inner, slice) => {
            let items = eval_node(inner, doc, sel, focus, now);
            match slice {
                Some(s) => apply_slice(items, s),
                None => items,
            }
        }
    }
}

fn eval_steps(
    steps: &[crate::query::Step],
    doc: &Document,
    sel: Sel,
    absolute: bool,
    scoped: bool,
    now: i64,
) -> Vec<usize> {
    let mut cur = sel;
    let mut result: Option<Vec<usize>> = None;
    for (n, step) in steps.iter().enumerate() {
        let axis = step.axis.unwrap_or(if n == 0 && scoped && !absolute {
            // The focused row belongs to the scoped universe.
            Axis::DescendantOrSelf
        } else if n == 0 {
            Axis::Descendant
        } else {
            Axis::Child
        });
        let selected = match &cur {
            Sel::Root => {
                // Root is one context node, so the step's filters and
                // slice apply plainly.
                let mut one = apply_axis(axis, Sel::Root, doc);
                one.retain(|&idx| step_allows(step, idx, doc, now));
                if let Some(slice) = &step.slice {
                    one = apply_slice(one, slice);
                }
                one
            }
            Sel::Items(items) => {
                // A step selects per context node: the axis, the
                // filters, and the slice all bind to each node
                // before the results combine, so `project/task[0]`
                // takes each project's first task rather than one
                // task overall (the spec's slicing rule).
                let mut combined = Vec::new();
                for &i in items {
                    let mut one = apply_axis(axis, Sel::Items(vec![i]), doc);
                    one.retain(|&idx| step_allows(step, idx, doc, now));
                    if let Some(slice) = &step.slice {
                        one = apply_slice(one, slice);
                    }
                    combined.extend(one);
                }
                combined.sort_unstable();
                combined.dedup();
                combined
            }
        };
        cur = Sel::Items(selected.clone());
        result = Some(selected);
    }
    result.unwrap_or_default()
}

/// Whether a step's type and predicate admit item `idx` (the slice
/// is positional, so it applies after, not here).
fn step_allows(step: &crate::query::Step, idx: usize, doc: &Document, now: i64) -> bool {
    if let Some(ty) = step.ty
        && doc.items[idx].kind() != ty
    {
        return false;
    }
    if let Some(pred) = &step.pred
        && !eval_pred(pred, idx, doc, now)
    {
        return false;
    }
    true
}

fn apply_axis(axis: Axis, sel: Sel, doc: &Document) -> Vec<usize> {
    match (axis, sel) {
        (Axis::Descendant | Axis::DescendantOrSelf, Sel::Root) => (0..doc.items.len()).collect(),
        (Axis::Child, Sel::Root) => (0..doc.items.len())
            .filter(|&i| doc.items[i].depth == 0)
            .collect(),
        (Axis::SelfAxis | Axis::Parent | Axis::Ancestor, Sel::Root) => Vec::new(),
        (Axis::AncestorOrSelf, Sel::Root) => (0..doc.items.len()).collect(),
        (Axis::Following | Axis::Preceding, Sel::Root) => Vec::new(),
        (Axis::FollowingSibling | Axis::PrecedingSibling, Sel::Root) => Vec::new(),
        (Axis::Descendant, Sel::Items(items)) => {
            items.into_iter().flat_map(|i| subtree(doc, i)).collect()
        }
        (Axis::DescendantOrSelf, Sel::Items(items)) => {
            let mut out = items.clone();
            out.extend(items.into_iter().flat_map(|i| subtree(doc, i)));
            out
        }
        (Axis::Child, Sel::Items(items)) => {
            items.into_iter().flat_map(|i| children(doc, i)).collect()
        }
        (Axis::SelfAxis, Sel::Items(items)) => items,
        (Axis::Parent, Sel::Items(items)) => {
            items.into_iter().flat_map(|i| doc.parent_of(i)).collect()
        }
        (Axis::Ancestor, Sel::Items(items)) => items
            .into_iter()
            .flat_map(|i| {
                // Root-first (document order), so a step slice
                // indexes the chain the way the old sorted results
                // did: [0] is the outermost ancestor.
                let mut chain = Vec::new();
                let mut cur = doc.parent_of(i);
                while let Some(a) = cur {
                    chain.push(a);
                    cur = doc.parent_of(a);
                }
                chain.reverse();
                chain
            })
            .collect(),
        (Axis::AncestorOrSelf, Sel::Items(items)) => items
            .into_iter()
            .flat_map(|i| {
                let mut chain = vec![i];
                let mut cur = doc.parent_of(i);
                while let Some(a) = cur {
                    chain.push(a);
                    cur = doc.parent_of(a);
                }
                chain.reverse();
                chain
            })
            .collect(),
        (Axis::Following, Sel::Items(items)) => items
            .into_iter()
            .flat_map(|i| {
                // Everything after the item's subtree closes.
                let end = subtree(doc, i).last().map_or(i + 1, |&last| last + 1);
                (end..doc.items.len()).collect::<Vec<_>>()
            })
            .collect(),
        (Axis::Preceding, Sel::Items(items)) => {
            // Everything before the item, ancestors excluded.
            items
                .into_iter()
                .flat_map(|i| {
                    let mut ancestors = Vec::new();
                    let mut cur = doc.parent_of(i);
                    while let Some(a) = cur {
                        ancestors.push(a);
                        cur = doc.parent_of(a);
                    }
                    (0..i)
                        .filter(|j| !ancestors.contains(j))
                        .collect::<Vec<_>>()
                })
                .collect()
        }
        (Axis::FollowingSibling, Sel::Items(items)) => items
            .into_iter()
            .flat_map(|i| match doc.parent_of(i) {
                Some(p) => children(doc, p)
                    .into_iter()
                    .filter(|&c| c > i)
                    .collect::<Vec<_>>(),
                // A top-level item's parent is the document root:
                // its siblings are the other top-level items, the
                // same set the child axis yields from Root. An item
                // deeper than top level with no parent (a document
                // opening indented) has no siblings at all.
                None if doc.items[i].depth == 0 => (0..doc.items.len())
                    .filter(|&j| doc.items[j].depth == 0 && j > i)
                    .collect(),
                None => Vec::new(),
            })
            .collect(),
        (Axis::PrecedingSibling, Sel::Items(items)) => items
            .into_iter()
            .flat_map(|i| match doc.parent_of(i) {
                Some(p) => children(doc, p)
                    .into_iter()
                    .filter(|&c| c < i)
                    .collect::<Vec<_>>(),
                None if doc.items[i].depth == 0 => (0..doc.items.len())
                    .filter(|&j| doc.items[j].depth == 0 && j < i)
                    .collect(),
                None => Vec::new(),
            })
            .collect(),
    }
}

/// All items strictly inside item `i`'s subtree, in document order.
fn subtree(doc: &Document, i: usize) -> Vec<usize> {
    let depth = doc.items[i].depth;
    let mut out = Vec::new();
    for (j, item) in doc.items.iter().enumerate().skip(i + 1) {
        if item.depth <= depth {
            break;
        }
        out.push(j);
    }
    out
}

/// Direct children of item `i`: the subtree members whose nearest
/// shallower item is `i` itself, so an over-indented line (its depth
/// skips a level) still counts as the child of its parenting item,
/// mirroring `parent_of`.
fn children(doc: &Document, i: usize) -> Vec<usize> {
    let depth = doc.items[i].depth;
    let mut out = Vec::new();
    for j in i + 1..doc.items.len() {
        if doc.items[j].depth <= depth {
            break;
        }
        if doc.parent_of(j) == Some(i) {
            out.push(j);
        }
    }
    out
}

fn eval_pred(pred: &Pred, idx: usize, doc: &Document, now: i64) -> bool {
    match pred {
        Pred::Group(inner) => eval_pred(inner, idx, doc, now),
        Pred::And(l, r) => eval_pred(l, idx, doc, now) && eval_pred(r, idx, doc, now),
        Pred::Or(l, r) => eval_pred(l, idx, doc, now) || eval_pred(r, idx, doc, now),
        Pred::Not(inner) => !eval_pred(inner, idx, doc, now),
        Pred::Cmp(cmp) => eval_cmp(cmp, idx, doc, now),
    }
}

/// Resolve a built-in or tag attribute on an item. `@text` is the
/// full body, `@type` the kind word, `@id` the runtime index; any
/// other name is a tag attribute (first occurrence wins; the
/// reserved names never resolve as tags).
fn resolve_attr(idx: usize, name: &str, doc: &Document) -> Option<String> {
    let body = &doc.items[idx].body;
    match name {
        "text" => Some(body.clone()),
        "type" => Some(
            match doc.items[idx].kind() {
                ItemKind::Project => "project",
                ItemKind::Task => "task",
                ItemKind::Note => "note",
            }
            .to_string(),
        ),
        "id" => Some(idx.to_string()),
        other => crate::tags::attribute(body, other).map(|v| v.into_owned()),
    }
}

fn eval_cmp(cmp: &Cmp, idx: usize, doc: &Document, now: i64) -> bool {
    // Existence test: an attribute with no relation and no value.
    if cmp.rel.is_none() && cmp.value.is_empty() {
        return match &cmp.attr {
            None => true,
            Some(AttrRef::Name(n)) => resolve_attr(idx, n, doc).is_some(),
            Some(AttrRef::Count(_)) => true,
        };
    }

    let (rel, mods) = cmp
        .rel
        .as_ref()
        .map_or((Rel::Contains, ""), |(r, m)| (*r, m.as_str()));

    let left = match &cmp.attr {
        None => Some(doc.items[idx].body.clone()),
        Some(AttrRef::Name(n)) => resolve_attr(idx, n, doc),
        Some(AttrRef::Count(path)) => {
            let n = eval_node(path, doc, Sel::Items(vec![idx]), None, now).len();
            Some(n.to_string())
        }
    };
    // A missing value on either side makes the comparison false.
    let Some(left) = left else {
        return false;
    };
    let Some(right) = resolve_value(&cmp.value, idx, doc, now) else {
        return false;
    };

    apply_rel(left, right, rel, mods, now)
}

fn resolve_value(parts: &[ValPart], idx: usize, doc: &Document, now: i64) -> Option<String> {
    if parts.is_empty() {
        return Some(String::new());
    }
    let mut out = Vec::with_capacity(parts.len());
    for part in parts {
        match part {
            ValPart::Str(s) => out.push(s.clone()),
            ValPart::Attr(name) => out.push(resolve_attr(idx, name, doc)?),
            ValPart::Count(path) => {
                let n = eval_node(path, doc, Sel::Items(vec![idx]), None, now).len();
                out.push(n.to_string());
            }
        }
    }
    Some(out.join(" "))
}

#[derive(Debug, Clone)]
enum Coerced {
    Str(String),
    Num(f64),
    Date(i64),
}

fn coerce(s: &str, mods: &str, now: i64) -> Option<Coerced> {
    if mods.contains('d') {
        return dates::parse(s, now).map(|d| Coerced::Date(d.0));
    }
    if mods.contains('n') {
        // A value with no numeric prefix parses as NaN, which is an
        // unparseable value, not a number: failed coercion compares
        // false (#37), including under inequality.
        let n = js_parse_float(s);
        return if n.is_nan() {
            None
        } else {
            Some(Coerced::Num(n))
        };
    }
    if mods.contains('s') {
        return Some(Coerced::Str(s.to_string()));
    }
    Some(Coerced::Str(s.to_lowercase()))
}

/// JavaScript-style `parseFloat`: the leading numeric prefix, or NaN.
fn js_parse_float(s: &str) -> f64 {
    let t = s.trim_start();
    let b = t.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let int_start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let frac_start = i;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
    }
    if i == int_start && i == frac_start {
        return f64::NAN;
    }
    let mut end = i;
    if end < b.len() && (b[end] == b'e' || b[end] == b'E') {
        let mut j = end + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let ds = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > ds {
            end = j;
        }
    }
    t[..end].parse().unwrap_or(f64::NAN)
}

fn apply_rel(left: String, right: String, rel: Rel, mods: &str, now: i64) -> bool {
    // `like` parses and never matches: the documented quirk.
    if rel == Rel::Like {
        return false;
    }
    // `matches` is a string relation: the pattern must reach the
    // engine verbatim, so it bypasses the case-lowering coercion
    // (the engine folds case itself) (#36). Date and numeric
    // coercion make every comparison false, as before.
    if rel == Rel::Matches && !mods.contains('l') && !mods.contains('d') && !mods.contains('n') {
        return regex_match(&left, &right, mods);
    }
    if mods.contains('l') {
        // List compare: both sides split on commas and normalize by
        // the case modifier; contains becomes membership, equality
        // becomes set equality.
        let norm = |x: &str| {
            if mods.contains('s') {
                x.to_string()
            } else {
                x.to_lowercase()
            }
        };
        let ls: Vec<String> = left.split(',').map(norm).collect();
        let rs: Vec<String> = right.split(',').map(norm).collect();
        let without_l: String = mods.chars().filter(|c| *c != 'l').collect();
        let mut a: Vec<&str> = ls.iter().map(String::as_str).collect();
        let mut b: Vec<&str> = rs.iter().map(String::as_str).collect();
        a.sort_unstable();
        b.sort_unstable();
        return match rel {
            Rel::Eq => a == b,
            Rel::Ne => a != b,
            Rel::Contains => rs.iter().any(|r| ls.iter().any(|l| l == r)),
            Rel::Beginswith => ls.iter().any(|l| rs.iter().any(|r| l.starts_with(r))),
            Rel::Endswith => ls.iter().any(|l| rs.iter().any(|r| l.ends_with(r))),
            // Regex elements stay raw: the engine folds case itself
            // and must see the operator escapes verbatim (#36).
            Rel::Matches => left
                .split(',')
                .any(|l| right.split(',').any(|r| regex_match(l, r, &without_l))),
            Rel::Like => false,
            Rel::Lt | Rel::Le | Rel::Gt | Rel::Ge => ls.iter().any(|l| {
                rs.iter()
                    .any(|r| apply_rel(l.clone(), r.clone(), rel, &without_l, now))
            }),
        };
    }

    // If either date is invalid, even inequality is false.
    let (Some(left), Some(right)) = (coerce(&left, mods, now), coerce(&right, mods, now)) else {
        return false;
    };
    match (left, right) {
        (Coerced::Num(a), Coerced::Num(b)) => match rel {
            Rel::Eq => a == b,
            Rel::Ne => a != b,
            Rel::Lt => a < b,
            Rel::Le => a <= b,
            Rel::Gt => a > b,
            Rel::Ge => a >= b,
            // The string relations do not apply to numbers.
            _ => false,
        },
        (Coerced::Date(a), Coerced::Date(b)) => match rel {
            Rel::Eq => a == b,
            Rel::Ne => a != b,
            Rel::Lt => a < b,
            Rel::Le => a <= b,
            Rel::Gt => a > b,
            Rel::Ge => a >= b,
            _ => false,
        },
        (Coerced::Num(_), _) | (_, Coerced::Num(_)) => false,
        (Coerced::Date(_), _) | (_, Coerced::Date(_)) => false,
        (Coerced::Str(a), Coerced::Str(b)) => match rel {
            Rel::Eq => a == b,
            Rel::Ne => a != b,
            Rel::Lt => a < b,
            Rel::Le => a <= b,
            Rel::Gt => a > b,
            Rel::Ge => a >= b,
            Rel::Contains => a.contains(&b),
            Rel::Beginswith => a.starts_with(&b),
            Rel::Endswith => a.ends_with(&b),
            Rel::Matches => regex_match(&a, &b, mods),
            Rel::Like => false,
        },
    }
}

/// `matches` with the failure semantics: an invalid pattern matches
/// nothing. The pattern compiles verbatim so operator escapes
/// survive; case-insensitive matching folds inside the engine, both
/// scalar and list (#36).
fn regex_match(text: &str, pattern: &str, mods: &str) -> bool {
    let ci = !mods.contains('s');
    crate::regex::Regex::new(pattern)
        .ok()
        .is_some_and(|re| re.is_match(text, ci))
}

fn apply_slice(items: Vec<usize>, slice: &Slice) -> Vec<usize> {
    let n = items.len() as i64;
    match slice {
        Slice::Single(k) => {
            if n == 0 {
                return Vec::new();
            }
            let i = if *k < 0 {
                (n + *k).max(0)
            } else {
                (*k).min(n - 1)
            };
            vec![items[i as usize]]
        }
        Slice::Range { start, end } => {
            let s = match start.unwrap_or(0).clamp(-n, n) {
                v if v < 0 => v + n,
                v => v,
            };
            let e = match end.unwrap_or(n).clamp(-n, n) {
                v if v < 0 => v + n,
                v => v,
            };
            let (s, e) = (s.clamp(0, n), e.clamp(0, n));
            if e <= s {
                Vec::new()
            } else {
                items
                    .into_iter()
                    .skip(s as usize)
                    .take((e - s) as usize)
                    .collect()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::document::Document;
    use crate::query::Query;

    fn doc(text: &str) -> Document {
        Document::load(text)
    }

    fn run(q: &str, d: &Document) -> Vec<usize> {
        Query::parse(q).unwrap().run(d)
    }

    #[test]
    fn defaults_apply() {
        let d = doc("Project:\n\t- buy socks\n\tnote about SOCKS\n");
        assert_eq!(run("socks", &d), vec![1, 2]);
        assert_eq!(run("@text contains socks", &d), vec![1, 2]);
        assert_eq!(run("contains[s] socks", &d), vec![1]);
    }

    #[test]
    fn missing_values_compare_false() {
        let d = doc("- a @due(2026-10-14)\n- b @nope\n");
        assert_eq!(run("@due", &d), vec![0]);
        assert_eq!(run("@due contains 2026", &d), vec![0]);
        assert_eq!(run("@due <[d] 2027", &d), vec![0]);
        assert_eq!(run("@nope <[d] 2027", &d), Vec::<usize>::new());
    }

    #[test]
    fn numeric_modifier_parses_prefixes_and_zero_padding() {
        let d = doc("- a @est(01)\n- b @est(2x)\n- c @est(x)\n");
        assert_eq!(run("@est =[n] 1", &d), vec![0]);
        assert_eq!(run("@est =[n] 2", &d), vec![1]);
        // "x" has no numeric prefix: NaN compares false, even to zero.
        assert_eq!(run("@est =[n] 0", &d), Vec::<usize>::new());
    }

    #[test]
    fn list_modifier_splits_commas() {
        let d = doc("- a @job(Jane,John)\n- b @job(Johny)\n");
        assert_eq!(run("@job contains[l] John", &d), vec![0]);
        assert_eq!(run("@job contains John", &d), vec![0, 1]);
    }

    #[test]
    fn like_never_matches() {
        let d = doc("- engine work\n");
        assert_eq!(run("@text like engine", &d), Vec::<usize>::new());
    }

    #[test]
    fn matches_uses_regex_and_fails_closed() {
        let d = doc("- abc123\n- nope\n");
        assert_eq!(run("@text matches \"a.c\\d+\"", &d), vec![0]);
        assert_eq!(run("@text matches \"[\"", &d), Vec::<usize>::new());
    }

    #[test]
    fn type_and_builtin_attributes() {
        let d = doc("P:\n\t- t\n\tnote\n");
        assert_eq!(run("project", &d), vec![0]);
        assert_eq!(run("@type = task", &d), vec![1]);
        assert_eq!(run("@id = 2", &d), vec![2]);
    }

    #[test]
    fn numeric_inequality_excludes_unparseable_values() {
        let d = doc("- good @rank(01)\n- invalid @rank(unknown)\n- absent\n");
        // A nonnumeric tag value is an unparseable value: it compares
        // false, including under inequality (#37).
        assert_eq!(run("@rank !=[n] 1", &d), Vec::<usize>::new());
        assert_eq!(run("@rank !=[n] 2", &d), vec![0]);
        assert_eq!(run("@rank =[n] 1", &d), vec![0]);
        // An unparseable right-hand operand compares false as well.
        assert_eq!(run("@rank =[n] unknown", &d), Vec::<usize>::new());
    }

    #[test]
    fn negated_regex_shorthands_keep_their_meaning() {
        let d = doc("abc\n123\n");
        // The uppercase shorthands match the complement, in default
        // and case-sensitive mode alike, bare and bracketed (#36).
        assert_eq!(run("matches \"^\\D+$\"", &d), vec![0]);
        assert_eq!(run("matches[s] \"^\\D+$\"", &d), vec![0]);
        assert_eq!(run("matches \"^\\d+$\"", &d), vec![1]);
        assert_eq!(run("matches \"^[\\D]+$\"", &d), vec![0]);
        assert_eq!(run("matches[s] \"^[\\D]+$\"", &d), vec![0]);
        // Case-insensitive literals still fold, case-sensitive still
        // exact.
        assert_eq!(run("matches \"ABC\"", &d), vec![0]);
        assert_eq!(run("matches[s] \"ABC\"", &d), Vec::<usize>::new());
    }

    #[test]
    fn slicing_clamps_and_counts_from_the_end() {
        let d = doc("- a\n- b\n- c\n");
        assert_eq!(run("task[300]", &d), vec![2]);
        assert_eq!(run("task[-300]", &d), vec![0]);
        assert_eq!(run("task[0:1]", &d), vec![0]);
        assert_eq!(run("task[0:-3]", &d), Vec::<usize>::new());
        assert_eq!(run("task[2:]", &d), vec![2]);
        assert_eq!(run("task[:2]", &d), vec![0, 1]);
    }

    #[test]
    fn set_operations() {
        let d = doc("P:\n\t- a @today\n\t- b @due(2026-10-31)\n\t- c @done");
        assert_eq!(run("@today union @due", &d), vec![1, 2]);
        assert_eq!(run("* except task", &d), vec![0]);
        assert_eq!(run("@today intersect @due", &d), Vec::<usize>::new());
    }

    #[test]
    fn count_relative_to_the_item() {
        let d = doc("P:\n\t- only child\nQ:\n\t- a\n\t- b");
        assert_eq!(run("count(.*) = 1", &d), vec![0]);
        assert_eq!(run("count(*) = 0", &d), vec![1, 3, 4]);
    }

    #[test]
    fn attribute_references_as_values() {
        let d = doc(
            "- a @start(2026-01-01) @due(2026-01-01)\n- b @start(2026-01-01) @due(2026-02-02)\n",
        );
        assert_eq!(run("@start = @due", &d), vec![0]);
    }

    #[test]
    fn multi_step_paths_chain_the_grammar_axes() {
        // / is descendant, so P's slash-chain reaches the deep item
        // through C without naming it.
        let d = doc("P:\n\tC:\n\t\t- deep\n\t- flat\n");
        assert_eq!(run("P/*//*", &d), vec![1, 2, 3]);
        // "." is the child separator: P's children matching "flat".
        assert_eq!(run("P.child::flat", &d), vec![3]);
        assert_eq!(run("P.child::*", &d), vec![1, 3]);
        // "/." mid-path is a descendant step then a child step.
        assert_eq!(run("P/.", &d), vec![2]);
    }

    #[test]
    fn exotic_axes() {
        let d = doc("A:\n\t- one\n\t- two\nB:\n\t- three\nC:");
        // items: 0 A, 1 one, 2 two, 3 B, 4 three, 5 C
        assert_eq!(run("two/ancestor::*", &d), vec![0]);
        assert_eq!(run("two/ancestor-or-self::*", &d), vec![0, 2]);
        assert_eq!(run("one/following-sibling::*", &d), vec![2]);
        assert_eq!(run("two/preceding-sibling::*", &d), vec![1]);
        // following: everything after two's subtree closes.
        assert_eq!(run("two/following::*", &d), vec![3, 4, 5]);
        // preceding: everything before two, ancestors excluded.
        assert_eq!(run("two/preceding::*", &d), vec![1]);
        assert_eq!(run("three/ancestor::*", &d), vec![3]);
    }

    #[test]
    fn scope_anchors_relative_paths_at_the_focus() {
        let d = doc("A:\n\t- a @x\nB:\n\t- b @x");
        // Unscoped: both @x items.
        assert_eq!(run("@x", &d), vec![1, 3]);
        // Scoped at A: the universe is A's subtree including the
        // focused row; only the item actually carrying @x matches.
        assert_eq!(
            Query::parse("@x").unwrap().run_scoped_at(&d, Some(0), 0),
            vec![1]
        );
        // Scoped at B likewise.
        assert_eq!(
            Query::parse("@x").unwrap().run_scoped_at(&d, Some(3), 0),
            vec![3]
        );
        // Absolute paths ignore the scope.
        assert_eq!(
            Query::parse("//*").unwrap().run_scoped_at(&d, Some(0), 0),
            (0..4).collect::<Vec<_>>()
        );
    }

    #[test]
    fn slices_bind_per_context_node() {
        // items: 0 P, 1 a, 2 a2, 3 b, 4 Q, 5 c, 6 d
        let d = doc("P:\n\t- a\n\t\t- a2\n\t- b\nQ:\n\t- c\n\t- d\n");
        // Each project's first task, not one task overall.
        assert_eq!(run("project/task[0]", &d), vec![1, 5]);
        // Negative indices count within each node too.
        assert_eq!(run("project/task[-1]", &d), vec![3, 6]);
        // The spec's own example shape: each project's first open
        // item, the project itself included.
        let d = doc("P:\n\t- x @done\n\t- y\nQ:\n\t- z @done\n");
        assert_eq!(run("project *//not @done[0]", &d), vec![0, 3]);
    }

    #[test]
    fn over_indented_lines_are_children_of_their_parenting_item() {
        // items: 0 A, 1 child, 2 deep (three tabs), 3 sibling
        let d = doc("A:\n\t- child\n\t\t\t- deep\n\t- sibling\n");
        assert_eq!(run("A/child::*", &d), vec![1, 3]);
        // parent_of says deep's parent is child; the child axis now
        // agrees in both directions.
        assert_eq!(run("child/child::*", &d), vec![2]);
        assert_eq!(run("deep/parent::*", &d), vec![1]);
        // child's siblings are A's children after it.
        assert_eq!(run("child/following-sibling::*", &d), vec![3]);
    }

    #[test]
    fn top_level_items_are_siblings_under_the_document_root() {
        // items: 0 Zed, 1 one, 2 Yak, 3 two, 4 plain note
        let d = doc("Zed:\n\t- one\nYak:\n\t- two\n- plain note");
        assert_eq!(run("Zed/following-sibling::*", &d), vec![2, 4]);
        assert_eq!(run("Yak/preceding-sibling::*", &d), vec![0]);
        assert_eq!(run("Zed/preceding-sibling::*", &d), Vec::<usize>::new());
        assert_eq!(run("plain/following-sibling::*", &d), Vec::<usize>::new());
        // A document opening indented: its first item has no parent
        // and is not a root child, so it has no siblings at all.
        let d = doc("\t- a\n- b");
        assert_eq!(run("task/following-sibling::*", &d), Vec::<usize>::new());
    }

    #[test]
    fn ancestor_slices_index_root_first() {
        // items: 0 A, 1 B, 2 x
        let d = doc("A:\n\tB:\n\t\t- x\n");
        // The chains run document order: [0] is the outermost
        // ancestor, [-1] the nearest (or the item itself).
        assert_eq!(run("x/ancestor::*[0]", &d), vec![0]);
        assert_eq!(run("x/ancestor::*[-1]", &d), vec![1]);
        assert_eq!(run("x/ancestor-or-self::*[0]", &d), vec![0]);
        assert_eq!(run("x/ancestor-or-self::*[-1]", &d), vec![2]);
        assert_eq!(run("x/ancestor-or-self::*", &d), vec![0, 1, 2]);
    }
}
