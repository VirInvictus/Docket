# Docket

Plain-text task lists for Linux. Docket is a native GTK4 editor for
the TaskPaper file format: projects end with a colon, tasks start
with a dash, notes are everything else, and `@tags` mark things up.
Your files stay plain text that any editor can open; Docket makes
them look, fold, and filter like an outliner without ever taking the
text away from you. Fold and focus projects, organize with structural editing,
filter with date-aware searches, and return to saved searches without
changing the file format.

<p align="center">
  <img src="data/screenshots/docket-dark.png" alt="Docket: the start page with a working checklist, live searches, tags, and the sidebar" width="880">
</p>

The design contract lives in [spec.md](spec.md); the work plan in
[roadmap.md](roadmap.md).

## Status

v1.2.0 adds next and previous project navigation, retires the
layout probe from the shipped binary, and runs the display tests
in CI; v1.1.7 kept a filtered list filtered while you edit and
targeted the right project when titles repeat; v1.1.6 made
trailing blank lines survive every save, kept external edits safe
from autosave, and stopped cut from erasing folded content. The full format, search, and date engine; a folding editor with the
complete fold-command cluster, structural editing (moves, Delete
Items, Select Branch, Format As), and focus; live filtering with
the full query language; a sidebar of projects, saved searches,
and tags; tag completion in the editor and the searchbar; Archive
Done; the command surface in a headerbar menu; a working start
page with embedded searches; and new-from-template. The post-1.0
candidates (command palette, stylesheets, a CLI) are sequenced in
the roadmap.

## Installing

Release builds ship from [GitHub Releases](https://github.com/VirInvictus/Docket/releases)
as an x86_64 `tar.zst` carrying the installed-prefix tree
(`usr/bin/docket`, the launcher, metadata, and icons). The binary
is built on current Fedora, so the host needs GLIBC 2.39 or
newer and the GTK 4 and GtkSourceView 5 runtime libraries
(`gtk4` and `gtksourceview5` on Fedora; `libgtk-4-1` and
`libgtksourceview-5-0` on Debian-family; the `-dev` packages are
only for building from source):

```sh
sudo tar --zstd -xf docket-vX.Y.Z-x86_64.tar.zst -C /
docket
```

To install without root, extract anywhere and run the `docket`
binary inside the unpacked tree, or copy its `usr/` over
`~/.local/`. A Flatpak manifest targeting the GNOME 50 runtime
ships in `data/` (the sandbox carries its own runtime, so the
Flatpak has no host-library requirements):

```sh
flatpak-builder --user --install --force-clean build-dir \
  data/io.github.virinvictus.Docket.yml
flatpak run io.github.virinvictus.Docket
```

## Building

Rust (edition 2024) with GTK 4 and GtkSourceView 5:

```sh
cargo build --release
./target/release/docket
```

System packages: `libgtk-4-dev` and `libgtksourceview-5-dev` (names
vary by distribution).

## Your first list

Launch `docket` and type a few lines: a project is a line ending
in `:`, and tasks start with `- `. Save the list with Save As
(Ctrl+Shift+S) to name it, for example
`~/Documents/todo.taskpaper`; Docket autosaves from then on.
Reopen it later by passing the path: `docket ~/Documents/todo.taskpaper`.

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
