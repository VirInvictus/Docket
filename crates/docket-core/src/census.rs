//! The document census: the tag and project inventories the sidebar
//! and completion draw from, per the spec's sidebar model.

use std::collections::BTreeMap;

/// Every tag name in the document with its distinct values, sorted
/// by name; values sorted, empty strings skipped, comma-list values
/// split into separate entries. `exclude` drops names before they
/// are observed at all.
pub fn tag_census(text: &str, exclude: &[String]) -> BTreeMap<String, Vec<String>> {
    let mut names: Vec<String> = Vec::new();
    let mut values: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for line in text.split('\n') {
        for (name, value) in crate::tags::scan(line)
            .into_iter()
            .map(|t| (t.name.to_string(), t.value.map(|v| v.into_owned())))
        {
            // Excluded names drop before they are observed at all.
            if exclude.iter().any(|x| x == &name) {
                continue;
            }
            if !names.iter().any(|x| x == &name) {
                names.push(name.clone());
            }
            // A valueless tag still joins the census with an empty
            // value set; comma lists split into separate values.
            for piece in value.unwrap_or_default().split(',') {
                let piece = piece.trim();
                if piece.is_empty() {
                    continue;
                }
                let set = values.entry(name.clone()).or_default();
                if !set.iter().any(|x| x == piece) {
                    set.push(piece.to_string());
                }
            }
        }
    }
    let _ = &mut values;
    let mut out = BTreeMap::new();
    for name in names {
        let mut vals = values.remove(&name).unwrap_or_default();
        vals.sort();
        out.insert(name, vals);
    }
    out
}

/// A project row for the sidebar: line index, display name (content
/// minus trailing tags, colon retained), nesting depth among projects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRow {
    pub line: usize,
    pub name: String,
    /// Nesting level among sidebar-listed projects (top-level = 0).
    pub level: usize,
}

/// The line's indentation depth in tabs.
fn depth(line: &str) -> usize {
    line.chars().take_while(|&c| c == '\t').count()
}

/// Whether a line is blank (its body past the tabs is all
/// whitespace), matching the document model's blank-line rule.
fn is_blank(line: &str) -> bool {
    line.trim_start_matches('\t')
        .chars()
        .all(char::is_whitespace)
}

/// The sidebar's project inventory: project-type items whose entire
/// ancestor chain is projects, nested by depth. A project nested
/// under a task or note is not listed.
pub fn project_rows(text: &str) -> Vec<ProjectRow> {
    use crate::item::ItemKind;
    let lines: Vec<&str> = text.split('\n').collect();
    // Effective depths in one reverse pass: a blank line adopts the
    // next non-empty line's depth (the document model's rule), so a
    // separator between a parent and its child is a sibling, not a
    // broken ancestor chain. Trailing blanks sit at top level.
    let mut depths = vec![0usize; lines.len()];
    let mut next_depth = 0usize;
    for i in (0..lines.len()).rev() {
        if is_blank(lines[i]) {
            depths[i] = next_depth;
        } else {
            depths[i] = depth(lines[i]);
            next_depth = depths[i];
        }
    }
    let mut out = Vec::new();
    let mut stack: Vec<usize> = Vec::new(); // levels of listed projects
    // The ancestor chain as a monotonic stack of (depth, project?):
    // after popping entries at or past the current depth it holds
    // exactly the nearest preceding line at each strictly shallower
    // depth, which is the chain the document model's parenting walks
    // (#28: the per-project reverse scan was quadratic).
    let mut chain: Vec<(usize, bool)> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let depth = depths[i];
        let content = line.trim_start_matches('\t');
        let is_project = crate::classify::kind(content) == ItemKind::Project;
        while chain.last().is_some_and(|&(d, _)| d >= depth) {
            chain.pop();
        }
        let ancestors_all_projects = chain.iter().all(|&(_, p)| p);
        if !is_project {
            // A non-project item still occupies a depth slot; pop the
            // stack back to this item's depth so sibling structure
            // stays right.
            stack.retain(|&d| d < depth);
            chain.push((depth, false));
            continue;
        }
        if !ancestors_all_projects {
            stack.retain(|&d| d < depth);
            chain.push((depth, true));
            continue;
        }
        while stack.last().is_some_and(|&d| d >= depth) {
            stack.pop();
        }
        let level = stack.len();
        stack.push(depth);
        chain.push((depth, true));
        // Display name: content minus trailing tag run, colon kept.
        let name = crate::classify::content(content).to_string();
        out.push(ProjectRow {
            line: i,
            name,
            level,
        });
    }
    out
}

/// The inline completion for searchbar text whose tail is a partial
/// `@tag`, drawn from `names` (census tag names, no `@`): returns the
/// char offset of the `@` and the completed tag name, so the caller
/// can insert `name` after the `@` and select what the typist has
/// not yet typed. None when the text does not end in a completable
/// partial: a bare `@`, a tail already inside a value or quoted
/// string, a prefix no name extends, or a prefix that is already a
/// full name.
pub fn search_tag_completion(text: &str, names: &[String]) -> Option<(usize, String)> {
    let chars: Vec<char> = text.chars().collect();
    let at = chars.iter().rposition(|&c| c == '@')?;
    let tail = &chars[at + 1..];
    if tail.is_empty()
        || tail
            .iter()
            .any(|&c| c.is_whitespace() || c == '(' || c == ')' || c == '"')
    {
        return None;
    }
    let partial: String = tail.iter().collect();
    let mut candidates: Vec<&str> = names
        .iter()
        .map(String::as_str)
        .filter(|n| n.starts_with(&partial))
        .collect();
    match candidates.len() {
        0 => None,
        1 => {
            let name = candidates[0];
            if name == partial {
                None
            } else {
                Some((at, name.to_string()))
            }
        }
        _ => {
            candidates.sort_unstable();
            let shared = common_prefix(&candidates);
            if shared.chars().count() > partial.chars().count() {
                Some((at, shared))
            } else {
                None
            }
        }
    }
}

fn common_prefix(names: &[&str]) -> String {
    let mut out = String::new();
    let mut iters: Vec<std::str::Chars> = names.iter().map(|n| n.chars()).collect();
    loop {
        let mut next = None;
        for it in &mut iters {
            let c = match it.next() {
                Some(c) => c,
                None => return out,
            };
            match next {
                None => next = Some(c),
                Some(p) if p == c => {}
                Some(_) => return out,
            }
        }
        out.push(next.unwrap());
    }
}

/// A saved search row: label (content minus trailing tags) and the
/// `@search(value)` query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchRow {
    pub line: usize,
    pub label: String,
    pub query: String,
}

/// Saved searches from a document's text: every line carrying
/// `@search(query)` in document order.
pub fn search_rows(text: &str) -> Vec<SearchRow> {
    let mut out = Vec::new();
    for (i, line) in text.split('\n').enumerate() {
        for tag in crate::tags::scan(line) {
            if tag.name == "search"
                && let Some(value) = &tag.value
            {
                let label = crate::classify::content(line)
                    .trim_start_matches('\t')
                    .trim_end()
                    .to_string();
                out.push(SearchRow {
                    line: i,
                    label: label.trim_end().to_string(),
                    query: value.clone().into_owned(),
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "Home:\n\tErrands:\n\t\t- milk @a(1)\n\tWork:\n\t\t- report @due(2026-10-20)\n- loose note @b\n";

    #[test]
    fn tag_census_collects_names_and_distinct_values() {
        let text = "- a @due(2026-10-01)\n- b @due(2026-10-02) @p\n- c @due\n- d @p\n";
        let census = tag_census(text, &[]);
        let due = &census["due"];
        assert_eq!(
            due,
            &vec!["2026-10-01".to_string(), "2026-10-02".to_string()]
        );
        let p = &census["p"];
        assert_eq!(p, &Vec::<String>::new());
    }

    #[test]
    fn comma_lists_split_into_separate_values() {
        let census = tag_census("- x @job(Jane, John)\n- y @job(Jane)\n", &[]);
        assert_eq!(census["job"], vec!["Jane".to_string(), "John".to_string()]);
    }

    #[test]
    fn project_rows_skip_projects_under_non_projects() {
        let rows = project_rows(DOC);
        // Errands is a project under Home (project) - listed. Work
        // likewise. "loose note" is not a project at all.
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].name, "Home:");
        assert_eq!(rows[0].level, 0);
        assert_eq!(rows[1].name, "Errands:");
        assert_eq!(rows[1].level, 1);
        assert_eq!(rows[2].name, "Work:");
        assert_eq!(rows[2].level, 1);
    }

    #[test]
    fn project_rows_require_project_ancestors() {
        let text = "- a task:\n\tNested:\n\t\t- x\n";
        // "Nested" is a project but its ancestor is a task: not listed.
        assert!(project_rows(text).is_empty());
    }

    #[test]
    fn project_rows_survive_sibling_items_at_intermediate_depths() {
        let text =
            "Work:\n\t- buy supplies\n\tProject Phoenix:\n\t\tSubproject Alpha:\n\t\t\t- x\n";
        let rows = project_rows(text);
        // Alpha's ancestor chain is Phoenix and Work; the sibling
        // task parked above Phoenix is an uncle, not an ancestor,
        // and must not disqualify it.
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[2].name, "Subproject Alpha:");
        assert_eq!(rows[2].level, 2);
    }

    #[test]
    fn project_rows_climb_across_blank_separators() {
        let text = "Home:\n\n\tErrands:\n\t\t- milk\n\n\tWork:\n";
        let rows = project_rows(text);
        // A blank line adopts the next non-empty line's depth, so it
        // separates siblings instead of breaking the ancestor chain.
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].name, "Home:");
        assert_eq!(rows[1].name, "Errands:");
        assert_eq!(rows[1].level, 1);
        assert_eq!(rows[2].name, "Work:");
        assert_eq!(rows[2].level, 1);
    }

    #[test]
    fn large_flat_outlines_list_every_project() {
        // 16k consecutive top-level projects: every row lists at
        // level 0, in order, and the census stays linear (#28).
        let text: String = (0..16_000).map(|i| format!("P{i}:\n")).collect();
        let rows = project_rows(&text);
        assert_eq!(rows.len(), 16_000);
        assert!(rows.iter().all(|r| r.level == 0));
        assert!(rows.windows(2).all(|w| w[0].line + 1 == w[1].line));
    }

    #[test]
    fn long_blank_runs_keep_the_surrounding_projects() {
        // A 16k blank run between two projects: the blanks adopt the
        // child's depth, the chain stays intact, both projects list.
        let mut text = String::from("A:\n");
        text.push_str(&"\n".repeat(16_000));
        text.push_str("\t- child\nB:\n");
        let rows = project_rows(&text);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "A:");
        assert_eq!(rows[1].name, "B:");
        assert_eq!(rows[1].level, 0);
    }

    #[test]
    fn search_rows_find_the_tagged_lines() {
        let text = "Searches:\n\tToday @search(@today union @due <[d] tomorrow)\n\tNot Done @search(not @done)\n";
        let rows = search_rows(text);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].label, "Today");
        assert_eq!(rows[0].query, "@today union @due <[d] tomorrow");
        assert_eq!(rows[1].label, "Not Done");
    }

    #[test]
    fn completion_extends_a_unique_tag() {
        let names = vec!["done".to_string(), "due".to_string()];
        assert_eq!(
            search_tag_completion("find @don", &names),
            Some((5, "done".to_string()))
        );
        // The offset counts chars, so multibyte text before the @
        // still lands the insertion point right.
        assert_eq!(
            search_tag_completion("éé @don", &names),
            Some((3, "done".to_string()))
        );
    }

    #[test]
    fn completion_takes_the_common_prefix_of_several() {
        let names = vec!["dot".to_string(), "done".to_string()];
        assert_eq!(
            search_tag_completion("@d", &names),
            Some((0, "do".to_string()))
        );
        // Already at the common prefix: nothing to add.
        assert_eq!(search_tag_completion("@do", &names), None);
    }

    #[test]
    fn completion_skips_full_names_values_and_bare_at() {
        let names = vec!["done".to_string()];
        assert_eq!(search_tag_completion("@done", &names), None);
        assert_eq!(search_tag_completion("@done(2026", &names), None);
        assert_eq!(search_tag_completion("@due \"quoted", &names), None);
        assert_eq!(search_tag_completion("@", &names), None);
        assert_eq!(search_tag_completion("@zzz", &names), None);
        assert_eq!(search_tag_completion("no tag here", &names), None);
    }
}
