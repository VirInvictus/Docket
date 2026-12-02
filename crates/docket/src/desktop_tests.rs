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
