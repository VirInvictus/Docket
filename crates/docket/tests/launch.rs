use std::process::{Command, Output};

fn docket(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_docket"))
        .args(args)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .unwrap()
}

#[test]
fn help_lists_the_template_option() {
    let help = docket(&["--help"]);
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("--template"));
}

#[test]
fn malformed_template_options_are_reported_without_opening_a_window() {
    for args in [
        ["--template"].as_slice(),
        ["--template", "No such template"].as_slice(),
        ["--template=No such template"].as_slice(),
        ["--template="].as_slice(),
    ] {
        let output = docket(args);
        assert!(!output.status.success(), "{args:?}");
        let error = String::from_utf8_lossy(&output.stderr);
        if args.len() == 1 && args[0] == "--template" {
            assert!(
                error.contains("--template") && !error.contains("Unknown option"),
                "{error}"
            );
        } else {
            assert!(error.contains("Unknown template"), "{error}");
        }
    }
}
