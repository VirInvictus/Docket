# Docket

Plain-text task lists for Linux. Docket is a native GTK4 editor for
the TaskPaper file format: projects end with a colon, tasks start
with a dash, notes are everything else, and `@tags` mark things up.
Your files stay plain text that any editor can open; Docket makes
them look, fold, and filter like an outliner without ever taking the
text away from you.

<p align="center">
  <img src="data/screenshots/docket-dark.png" alt="Docket: the start page with a working checklist, live searches, tags, and the sidebar" width="880">
</p>

The design contract lives in [spec.md](spec.md); the work plan in
[roadmap.md](roadmap.md).

## Status

v1.1.7 keeps a filtered list filtered while you edit, targets the
right project when titles repeat, and archives mixed branches
once; v1.1.6 made trailing blank lines survive every save, kept
external edits safe from autosave, and stopped cut from erasing
folded content. The full format, search, and date engine; a folding editor with the
complete fold-command cluster, structural editing (moves, Delete
Items, Select Branch, Format As), and focus; live filtering with
the full query language; a sidebar of projects, saved searches,
and tags; tag completion in the editor and the searchbar; Archive
Done; the command surface in a headerbar menu; a working start
page with embedded searches; and new-from-template. The post-1.0
candidates (command palette, stylesheets, a CLI) are sequenced in
the roadmap.

## Installing

A Flatpak manifest targeting the GNOME 50 runtime ships in `data/`:

```sh
flatpak-builder --user --install --force-clean build-dir \
  data/io.github.virinvictus.Docket.yml
flatpak run io.github.virinvictus.Docket
```

## Building

Rust (edition 2024) with GTK 4 and GtkSourceView 5:

```sh
cargo build --release
```

System packages: `libgtk-4-dev` and `libgtksourceview-5-dev` (names
vary by distribution).

## Format compatibility

Docket reads and writes `.taskpaper` documents and implements the
format, search language, and date system documented in the public
[TaskPaper User's Guide](https://guide.taskpaper.com/), with
behavior cross-checked against the format author's MIT-licensed
reference libraries. Docket is an independent implementation: it is
not affiliated with or endorsed by Hog Bay Software, whose TaskPaper
application and name remain theirs.

## Reporting issues

Use the [issue tracker](https://github.com/VirInvictus/Docket/issues) for reproducible defects. Include the project version, relevant environment details and reproduction steps; remove credentials and private data from logs or examples.

## On the site

The [Docket entry](https://virinvictus.github.io/codex/docket/) in the Vir Invictus software catalogue.

## License

MIT. See [LICENSE](LICENSE).
