# Patchnotes

Newest first.

## v1.2.0 (2026-12-28)

- Next and Previous project jump between visible headers in
  document order (Ctrl+Down and Ctrl+Up, with menu entries in the
  Outline section). Headers hidden by a fold or the active view
  are skipped, both ends are no-ops, and the jump is view-only:
  the search, folds, and the file bytes never change (#33).
- The development-only layout probe left the shipped binary:
  launching with its old environment variable is inert, and the
  row-count assertion moved into the display-dependent test lane
  (#35).
- The display-required desktop tests run in CI on a headless
  Weston session, one process per test, against synthetic XDG
  paths; the headless suite stays untouched (#38).
- The lockfile's four yanked crates refreshed to the newest
  compatible releases (field-offset 0.3.8, pin-project-lite
  0.2.19, serde 1.0.230), with the Flatpak offline source list
  regenerated at the same revision (#39).
- The roadmap collapsed to shipped records plus open work, the
  spec's view-state section names what is actually persisted, the
  README gained a release-download path and a first-list example,
  and the release history marks v1.1.3 as an unpublished bump
  carried by v1.1.4 (#29, #30, #31, #32).

## v1.1.7 (2026-12-28)

- Editing a filtered list keeps the query ruling visibility. Every
  refresh, fold command, structural edit, and clean external
  reload routes through one visibility pass: matches recalculate
  from the updated text, unrelated rows stay hidden, and clearing
  the search restores the previously folded view (#25).
- Focus targets the project you picked, not the first project with
  the same title. Focus identity carries the line's occurrence
  ordinal, so identical headers keep distinct scopes through edits
  above them, and a deleted target drops the scope (#26).
- Focus In and Focus Out run one command each: the editor key
  controller and the menu actions share the same transition code,
  so future focus fixes land once (#34).
- Archive Done moves a completed branch once. A done descendant
  under an unfinished note inside a moved subtree rides along
  instead of becoming a second archive root, and repeating the
  action changes nothing (#27).
- Regex searches keep the negative shorthand classes pointing the
  right way: `\D`, `\W`, and `\S` match the complement of their
  lowercase forms, bare and bracketed, in default and
  case-sensitive mode. The pattern compiles verbatim and
  case-insensitive matching folds inside the engine, in scalar and
  list comparisons alike (#36).
- Numeric inequality treats a nonnumeric tag value as an
  unparseable value, which compares false, instead of matching it
  under inequality (#37).
- The sidebar's project census walks large outlines in linear
  time: effective blank depths resolve in one reverse pass and
  ancestor eligibility climbs a stack in one forward pass, with
  the census API and the GTK callers unchanged (#28).

## v1.1.6 (2026-12-28)

- Trailing blank items survive every round trip. A final newline
  loads as one trailing blank item and serializes back as that
  newline, so a document no longer loses one blank line per
  load-and-save pass. The reference libraries' own rule; the
  spec's no-trailing-newline sentence now carries this one
  exception (#21).
- Autosave never replaces external edits queued for reload. If the
  file on disk no longer holds the bytes the draft is based on,
  the save stops, the draft stays in the editor, and the retry
  flow directs to Save As (#22).
- Cut removes only the visible ranges. Hidden descendants stay in
  the document, the clipboard always agrees with what was removed,
  and a multi-range cut is one undo unit (#23).
- Closing or opening over an edited untitled list asks first. The
  guard covers new lists and template windows until the first
  successful Save As names the file; untouched windows close
  without a prompt (#24).

## v1.1.5 (2026-12-02)

- New from Template opens the chosen template in an untitled window.
  Docket accepts both forms of the template option and reports an
  unknown or missing name before opening a window (#11).
- Out-of-range dates compare false without interrupting the rest of
  the search. Duration conversion, accumulation, and calendar shifts
  reject values outside the millisecond timeline (#12).

## v1.1.4 (2026-12-02)

- Autosave and Save As finish writing a replacement before committing
  it to disk. A write failure leaves the previous file intact. The editor
  keeps the draft and offers Retry Save and Save As. If another editor
  changed the original while the draft was pending, use Save As to keep
  both versions (#13).

## v1.1.3 (2026-11-20)

(This version was never tagged or published: the change below
landed on main as a version-bump commit, and v1.1.4 is the
published release that carries it.)

- vir-gtk lock moved 1.4.3 → 1.5.0 (`d37ef6e`): the shared base
  sheet's checked/active default went quiet (upstream issue #1; state
  display stops spending the accent). Docket restates no button state
  rules and has no checked-toggle surfaces, so the only observable
  delta is every button's press flash going from the dragonRed paint
  to the quiet raised-tone lift. No code changes of Docket's own.

## v1.1.2 (2026-11-16)

- The query engine's item-path semantics now match the spec's own
  pinned reading, three defects deep in the evaluator: step slices
  bind per context node, so `project/task[0]` yields each project's
  first task instead of one task overall (the spec's own example,
  `project *//not @done[0]`, behaves as written); an over-indented
  line is a child of its nearest shallower item on both the parent
  and child axes, which previously disagreed; and top-level items
  are siblings under the document root, so `following-sibling` and
  `preceding-sibling` stop coming up empty at the outline's top.
  Ancestor chains stay in document order, so slices on
  `ancestor::` and `ancestor-or-self::` keep naming the outermost
  step first. The whole existing case table passes unchanged; the
  new readings are pinned by four new tests.

## v1.1.1 (2026-11-16)

- The issue-triage repair pass: seven traced defects; the four
  engine-level ones are pinned by new tests, and the editor's three
  were fixed at the exact lines the traces named (the app crate
  carries smoke tests only). Folding no longer panics on multibyte
  content (the fold depth mixed a character count with a UTF-8 byte
  length and underflowed on any accented or CJK line). Expand Items
  expands instead of collapsing (its polarity was hardcoded to
  collapse). Focus In zooms to the focused subtree again: the focus
  query was an absolute path, which the scope contract makes ignore
  the focus, so the whole document stayed visible.
- Line-block edits keep documents well-formed at the file's edges:
  moving a block to the end of a file without a trailing newline
  (the canonical form) no longer glues it onto the last line,
  duplicating the final line no longer appends a second copy on the
  same line, and a move out of the last row separates cleanly in
  both directions. Every move preserves the source's trailing
  newline state.
- Selections ending at column zero (Shift+Down, a drag to the next
  line's start) no longer pull that unselected line into block
  commands: indent, delete, done, move, and the fold commands act
  on exactly the lines selected.
- The sidebar keeps nested projects whose siblings include tasks:
  the ancestor walk compared every shallower line against the
  original depth, so an uncle item parked between a parent project
  and a sub-project dropped the sub-project from the list. Blank
  separator lines no longer break the ancestor chain either; they
  adopt the next non-empty line's depth, the document model's own
  rule.
- Historical dates before a zone's first recorded transition
  resolve to the pre-transition standard offset instead of the most
  recent transition's offset.

## v1.1.0 (2026-11-13)

- The start page: the welcome document stops being four lines of
  instructions and becomes a working task list that demos the whole
  app in one screen, generated with live dates so the seeded Today
  search returns real rows the moment the app opens: a Start-here
  checklist teaching by doing, a one-screen format tour whose done
  line strikes itself through, an embedded Searches project with
  live queries, and a small dated project exercising priorities,
  contexts, and the archive.
- The document's embedded Searches rows reach the sidebar (the
  spec's either/or, finally wired): config searches come first,
  document searches join them by label. The tests pin the start
  page as valid idempotent TaskPaper, assert every embedded search
  parses, and prove the Today search hits.
- New from template mirrors the Quire pattern: a TEMPLATES registry
  of bundled files with headless tests (Project plan, This week,
  Packing list), a parameterized app.template action, and a menu
  section; the action spawns docket --template <name> into a fresh
  untitled window, per the one-window-per-document rule. The README
  now leads with the start-page screenshot.

## v1.0.0 (2026-10-13)

- The fold command cluster: Expand and Collapse Items with their
  Completely variants and the All By Level pair, keyed to the
  reference semantics. The Items commands act on the branches
  owning the selection with a leaf fallback to the nearest foldable
  ancestor (Collapse parks the caret there), Completely reaches
  whole subtrees, and By Level derives one document-wide level from
  the current folds. The digit chords match the hardware key, so
  they survive Shift turning the digits into punctuation.
- Structural editing: item-only moves past the previous or next row
  at their level (Move Branch keeps Ctrl+Alt+Shift+arrows and
  carries whole subtrees), Delete Items (a collapsed row's hidden
  descendants go with it, visible children stay and re-parent),
  Select Branch, and Format As project/task/note with the
  reference's text transformations: the colon drops before the
  trailing tag run and returns in front of it, the marker goes, and
  converting to the current type is a no-op.
- Focus: Focus In zooms to the caret's project, Focus Out pops to
  the parent project, Go Home returns, and a sidebar project click
  focuses the same way. Searches evaluate within the focus, and the
  focus is stored by content hash so edits above it cannot strand
  it.
- Tag completion in the editor: a completion provider proposing the
  document census as you type a tag, replacing the typed partial on
  activation. Clicking a tag or its value in editor text filters by
  it, like the sidebar.
- Settings and the done stamp: preferences live in
  ~/.config/docket/preferences.taskpaper; the completion-date
  preference (off by default) makes both done toggles stamp
  YYYY-MM-DD.
- The command surface: a headerbar menu grouping the list, item,
  outline, and search commands with accelerators, and New list
  opening a fresh window.

## v0.3.0 (2026-10-13)

- Outline behavior: folding (gutter markers, click to toggle, fold
  state persisted to a content-hash-keyed sidecar), smart enter
  with the spec's enter semantics (a project continues with a
  child task, an empty item exits the list), Tab/Shift-Tab indent,
  backspace-outdent, duplicate, group, branch moves, paste
  depth-shifting, Ctrl+D done toggling, and Archive Done on
  Ctrl+Shift+A, which indents its children under the archive.
- Filter and sidebar: a searchbar (Ctrl+Shift+F) running the full
  query language live over the document (parse errors surface as
  the empty result with the error style, Escape clears), results
  showing matches plus their ancestor chains with dimmed fold
  handles, inline tag completion in the searchbar drawn from the
  document census, and a sidebar with Home, nested projects (a
  project click scopes the search), saved searches seeded in
  ~/.config/docket/, and tags with their distinct values behind
  working include/exclude lists.
- The audit wave: folding content can no longer drop from the file
  (the save paths always write the canonical text), keyboard edits
  autosave immediately instead of on the next keystroke, paste
  inserts exactly once and pasting at the document end leaves no
  trailing newline, copy and cut stop the default handlers so
  folded text cannot leak, the done strikethrough covers content
  only, notes are italic, the editor holds keyboard focus from
  launch so the keymap works before the first click, and the query
  case table runs against a frozen reference instant.
- Packaging: the real application icon (the clipboard mark in
  Kanagawa Dragon, with the hicolor SVG and PNG ladder), a Flatpak
  manifest on the GNOME 50 runtime building offline against
  vendored cargo sources, and a tag-gated release workflow that
  attaches the installed-prefix artifact.

## v0.2.0 (2026-10-12)

- The format engine: the complete document model with the
  reference classification rules (project colon after the
  trailing tag run, three task markers, blank lines as empty note
  items), the tag engine with boundary and escaping rules, and a
  lossless idempotent writer proven over a fixture corpus of
  real-world quirks.
- The query engine: the full TaskPaper 3 search language
  (predicates with default-attribute and case-insensitivity
  fallbacks, all relations including the like-never-matches quirk,
  the [i]/[s]/[n]/[d]/[l] modifiers, booleans, type shortcuts,
  union/except/intersect, clamped slices, count()) with canonical
  stringification and the spec's failure semantics. The matches
  relation runs on a small stdlib-only regex engine with a step
  budget, so pathological patterns fail closed instead of hanging
  the live search.
- The full date grammar behind the [d] modifier: keywords, month
  and weekday names with this/next/last, start-of-unit forms,
  times, durations with the reference alias table, combinations,
  and a strict ISO 8601 fallback for timestamps and ISO week
  dates. Conformance vectors come from the author's MIT-licensed
  library specs.
- The full item-path grammar per the reference parser's separator
  table (/ is descendant, // descendant-or-self, . child, ..
  parent), all eleven axes, and focus/hoist scope anchoring via
  run_scoped_at.
- The application shell: a one-window-per-document editor with
  continuous autosave, external-change reload (the view never
  holds unsaved state), recents, the welcome first-run document,
  TaskPaper syntax presentation (projects bold, tags dimmed, done
  items struck through) in Kanagawa Dragon via vir-gtk, and the
  desktop file and AppStream metadata validated in CI.

## v0.1.0 (2026-10-12)

- Initial skeleton: two-crate workspace (docket-core engine, docket
  GTK4 app), spec and roadmap seeded from the public TaskPaper
  format and search documentation, CI (rustfmt, clippy, tests), and
  a placeholder logo. Phase 0; no end-user behavior yet.
