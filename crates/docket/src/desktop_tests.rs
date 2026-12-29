use super::*;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::time::{Duration, Instant};

/// Run with a display and disposable XDG config, data, and state directories.
#[test]
#[ignore = "requires a GTK display"]
fn failed_autosave_preserves_draft_and_retry_restores_external_reload() {
    gtk4::init().unwrap();
    let app = Application::builder()
        .application_id("io.github.virinvictus.Docket.SaveTest")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(gio::Cancellable::NONE).unwrap();
    let dir = std::env::temp_dir().join(format!("docket-desktop-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("list.taskpaper");
    let link = dir.join("link.taskpaper");
    fs::write(&path, "- Original\n").unwrap();
    symlink(&path, &link).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
    activate(&app, Some(&link), None);
    let doc = DOC.with(|slot| slot.borrow().clone().unwrap());

    doc.buffer.insert_at_cursor("- Draft\n");
    assert_eq!(fs::read_to_string(&path).unwrap(), "- Original\n");
    assert!(doc.save_status.is_visible());
    assert!(doc.save_error.text().contains("Could not save"));
    let draft = buffer_text(&doc);
    assert!(draft.contains("- Draft\n"));

    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&path, "- External write during failure\n").unwrap();
    pump_until(Duration::from_millis(500), || false);
    assert_eq!(buffer_text(&doc), draft);

    let retry_button = doc
        .save_error
        .next_sibling()
        .and_downcast::<gtk4::Button>()
        .unwrap();
    retry_button.emit_clicked();
    assert!(doc.save_status.is_visible());
    assert_eq!(buffer_text(&doc), draft);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "- External write during failure\n"
    );

    fs::write(&path, "- Original\n").unwrap();
    retry_button.emit_clicked();
    assert!(!doc.save_status.is_visible());
    assert_eq!(fs::read_to_string(&path).unwrap(), draft.as_str());
    assert_eq!(fs::read_link(&link).unwrap(), path);

    let external = dir.join("replacement");
    fs::write(&external, "- External replacement\n").unwrap();
    fs::rename(external, &path).unwrap();
    assert!(pump_until(Duration::from_secs(3), || {
        buffer_text(&doc) == "- External replacement\n"
    }));
    fs::write(&path, "- External write after replacement\n").unwrap();
    assert!(pump_until(Duration::from_secs(3), || {
        buffer_text(&doc) == "- External write after replacement\n"
    }));
    doc.window.close();
    fs::remove_dir_all(dir).unwrap();
}

fn pump_until(timeout: Duration, condition: impl Fn() -> bool) -> bool {
    let context = glib::MainContext::default();
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        while context.pending() {
            context.iteration(false);
        }
        if condition() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    condition()
}

/// External bytes that landed before monitor delivery survive the
/// next local edit: autosave keeps the draft and reports the
/// conflict instead of writing (#22).
#[test]
#[ignore = "requires a GTK display"]
fn autosave_keeps_draft_when_external_bytes_precede_monitor_delivery() {
    gtk4::init().unwrap();
    let app = Application::builder()
        .application_id("io.github.virinvictus.Docket.ConflictTest")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(gio::Cancellable::NONE).unwrap();
    let dir = std::env::temp_dir().join(format!("docket-conflict-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("list.taskpaper");
    fs::write(&path, "- Original\n").unwrap();
    activate(&app, Some(&path), None);
    let doc = DOC.with(|slot| slot.borrow().clone().unwrap());

    // A normal local edit autosaves as usual (cursor parked at the
    // document start so the inserted text lands first).
    doc.buffer.place_cursor(&doc.buffer.start_iter());
    doc.buffer.insert_at_cursor("- Draft\n");
    assert_eq!(fs::read_to_string(&path).unwrap(), "- Draft\n- Original\n");
    assert!(!doc.save_status.is_visible());

    // External bytes land; the monitor callback has not run yet.
    fs::write(&path, "- External edit\n").unwrap();
    doc.buffer.place_cursor(&doc.buffer.start_iter());
    doc.buffer.insert_at_cursor("- Local\n");
    assert_eq!(fs::read_to_string(&path).unwrap(), "- External edit\n");
    assert!(doc.save_status.is_visible());
    assert!(doc.save_error.text().contains("changed on disk"));
    let draft = buffer_text(&doc);
    assert!(draft.contains("- Draft\n") && draft.contains("- Local\n"));

    // The pending monitor delivery must not clobber the draft either.
    pump_until(Duration::from_millis(500), || false);
    assert_eq!(buffer_text(&doc), draft);
    assert_eq!(fs::read_to_string(&path).unwrap(), "- External edit\n");

    // Retry accepts the draft once the disk matches the sync point.
    let retry_button = doc
        .save_error
        .next_sibling()
        .and_downcast::<gtk4::Button>()
        .unwrap();
    fs::write(&path, "- Draft\n- Original\n").unwrap();
    retry_button.emit_clicked();
    assert!(!doc.save_status.is_visible());
    assert_eq!(fs::read_to_string(&path).unwrap(), draft.as_str());
    doc.window.close();
    fs::remove_dir_all(dir).unwrap();
}

/// Cut across collapsed branches removes exactly the visible text:
/// hidden descendants stay in the document, on the clipboard the
/// removal agrees with what was taken, and the whole cut is one undo
/// unit (#23).
#[test]
#[ignore = "requires a GTK display"]
fn cut_removes_only_visible_ranges_over_collapsed_branches() {
    gtk4::init().unwrap();
    let app = Application::builder()
        .application_id("io.github.virinvictus.Docket.CutTest")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(gio::Cancellable::NONE).unwrap();
    let dir = std::env::temp_dir().join(format!("docket-cut-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("list.taskpaper");
    let original = "P1:\n\t- a\n\t- b\nP2:\n\t- c";
    fs::write(&path, original).unwrap();
    activate(&app, Some(&path), None);
    let doc = DOC.with(|slot| slot.borrow().clone().unwrap());

    // Collapse P1: its children sit under the invisible tag.
    doc.folds.fold_lines(&[fold::content_hash("P1:")]);
    refresh_folds(&doc);
    let probe = doc.buffer.iter_at_line(1).unwrap();
    assert!(probe.has_tag(&doc.folds.tag));

    // Select the whole document and cut.
    doc.buffer
        .select_range(&doc.buffer.start_iter(), &doc.buffer.end_iter());
    // The same action signal the editor intercepts.
    let _: () = doc.view.emit_by_name("cut-clipboard", &[]);

    let left = buffer_text(&doc).to_string();
    assert_eq!(left, "\t- a\n\t- b");
    assert_eq!(fs::read_to_string(&path).unwrap(), "\t- a\n\t- b");

    // One undo unit restores the whole document.
    doc.buffer.undo();
    assert_eq!(buffer_text(&doc).to_string(), original);

    // The clipboard carries exactly what was removed.
    let clip = std::rc::Rc::new(std::cell::RefCell::new(None::<glib::GString>));
    let got = clip.clone();
    doc.view
        .display()
        .clipboard()
        .read_text_async(gio::Cancellable::NONE, move |result| {
            *got.borrow_mut() = result.ok().flatten();
        });
    assert!(pump_until(Duration::from_secs(3), || clip
        .borrow()
        .is_some()));
    assert_eq!(
        clip.borrow().as_deref(),
        Some("P1:\n\nP2:\n\t- c"),
        "clipboard and removal disagree"
    );
    doc.window.close();
    fs::remove_dir_all(dir).unwrap();
}

/// A close request holds an edited untitled list until confirmed
/// (#24); the guard itself knows the buffer left its baseline.
#[test]
#[ignore = "requires a GTK display"]
fn close_request_holds_an_edited_untitled_list() {
    gtk4::init().unwrap();
    let app = Application::builder()
        .application_id("io.github.virinvictus.Docket.UntitledTest")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(gio::Cancellable::NONE).unwrap();
    activate(&app, None, Some("Project plan"));
    let doc = DOC.with(|slot| slot.borrow().clone().unwrap());
    assert!(doc.path.borrow().is_none());
    assert!(!untitled_is_dirty(&doc));

    doc.buffer.insert_at_cursor("- distinctive task\n");
    assert!(untitled_is_dirty(&doc));
    doc.window.close();
    pump_until(Duration::from_millis(500), || false);
    // The guard stopped the close: the window and the draft remain.
    assert!(doc.window.is_visible());
    assert!(buffer_text(&doc).contains("- distinctive task\n"));

    // Once the guard retires (what the confirmed Discard closure
    // does), the same close request proceeds.
    *doc.untitled_baseline.borrow_mut() = None;
    assert!(!untitled_is_dirty(&doc));
    doc.window.close();
    assert!(pump_until(Duration::from_secs(3), || {
        !doc.window.is_visible()
    }));
}

/// An untouched template closes without a prompt, and a successful
/// Save As retires the untitled guard so the named file owns
/// persistence (#24).
#[test]
#[ignore = "requires a GTK display"]
fn save_as_retires_the_untitled_guard_and_close_proceeds() {
    gtk4::init().unwrap();
    let app = Application::builder()
        .application_id("io.github.virinvictus.Docket.SaveAsTest")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(gio::Cancellable::NONE).unwrap();
    let dir = std::env::temp_dir().join(format!("docket-saveas-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    activate(&app, None, Some("Project plan"));
    let doc = DOC.with(|slot| slot.borrow().clone().unwrap());
    assert!(!untitled_is_dirty(&doc));

    let path = dir.join("named.taskpaper");
    save_to(&doc, &path);
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(text, buffer_text(&doc).as_str());
    assert!(!untitled_is_dirty(&doc));
    doc.window.close();
    assert!(pump_until(Duration::from_secs(3), || {
        !doc.window.is_visible()
    }));
    fs::remove_dir_all(dir).unwrap();
}
