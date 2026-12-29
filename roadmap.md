# Roadmap

The 1.0 gate was the end of Phase 9: the parity core, 1:1 with
the TaskPaper editing surface. Phases 0 through 9 shipped between
2026-10-12 and 2026-10-13; the records below collapse the
original phase plan, and full release detail lives in
patchnotes.md and git history. The spec outranks this file.

## Shipped

- v0.1.0 (2026-10-12): Phase 0 skeleton: the two-crate workspace
  (docket-core engine, docket GTK4 app), spec, CI, scaffolding.
- v0.2.0 (2026-10-12): Phases 1 through 5: the format engine,
  the query language, the date grammar, item paths, and the app
  shell (autosave, external reload, highlighting, recents,
  desktop file and AppStream).
- v0.3.0 (2026-10-13): Phases 6 through 8: outline folding with
  the persisted sidecar and the keyboard editing set, the filter
  and sidebar UI, and the audit-and-packaging pass (Flatpak,
  icon, release job, the spec-compliance repairs).
- v1.0.0 (2026-10-13): Phase 9, the parity gate: the fold
  command cluster, settings, editor completion, tag clicks,
  structural editing, focus, and the discoverable command
  surface.
- v1.1.0 (2026-11-13): the start page became a working demo list;
  document-embedded searches reach the sidebar; New from
  Template arrives with a bundled template registry.
- v1.1.1 and v1.1.2 (2026-11-16): the issue-triage repair pass:
  seven traced defects fixed and pinned, and the query engine's
  item-path semantics matched to the spec's own pinned reading.
- v1.1.3 (2026-11-20, unpublished bump): the vir-gtk 1.5.0 lock
  bump; published via v1.1.4.
- v1.1.4 (2026-12-02): atomic autosave and Save As with draft
  recovery after a write failure: a failed save keeps the
  previous file and the draft. The external-change reload pauses
  while a failed draft is unresolved and resumes once it is
  resolved; it is not unconditional.
- v1.1.5 (2026-12-02): New from Template reports unknown or
  missing names before opening a window, and out-of-range dates
  compare false without interrupting the search.
- v1.1.6 (2026-12-28): the four silent-data-loss fixes: trailing
  blank items round-trip byte-stably, autosave refuses foreign
  bytes ahead of the monitor, cut removes only the visible
  ranges, and close and open guard edited untitled lists.
- v1.1.7 (2026-12-28): the correctness sweep: one visibility
  pass rules folds, search, and focus; focus identity survives
  same-titled projects; Archive Done moves each completed branch
  once; the negative regex shorthands and numeric inequality
  follow the failure semantics; the sidebar census runs in
  linear time.
- v1.2.0 (2026-12-28): next and previous visible project
  navigation; the layout probe left the shipped binary; the
  display-required desktop tests run in CI on headless Weston;
  the yanked-crate lockfile entries refreshed; and the roadmap,
  spec, README, and release history reconciled with what ships.

## Open (post-1.0 candidates, unsequenced)

- Command palette: Go to Anything, Move to Project, Tag With,
  date palettes; fuzzy matching with highlighted matches. The
  sequential project navigation actions (v1.2.0) stay
  independent of it.
- Item drag and drop, undo grouping beyond the buffer's own undo
- User stylesheets: a CSS-subset theming system over the
  editor's element model
- Multiple windows and tabs per document
- A `docket` CLI speaking the query language against files
  (filter, archive, tag) as the first scripting consumer
- Print support and a print stylesheet
- PlainTasks-flavored read compatibility (box bullets, spaced
  `@done (date)`, `@started` / `@lasted` conventions)
- Link recognition (URL, file, email; click to open)
