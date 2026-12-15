use std::process::Command;

fn gui(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_copperlid-gui"))
        .args(args)
        .output()
        .expect("execute desktop binary")
}

#[test]
fn help_and_version_do_not_require_display() {
    let help = gui(&["--help"]);
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("Usage: copperlid-gui"));
    let version = gui(&["--version"]);
    assert!(version.status.success());
    assert_eq!(
        String::from_utf8_lossy(&version.stdout).trim(),
        concat!("copperlid-gui ", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn invalid_arguments_fail_without_graphics() {
    assert_eq!(gui(&["unexpected"]).status.code(), Some(2));
    if !cfg!(target_os = "linux") {
        let output = gui(&[]);
        assert_eq!(output.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&output.stderr).contains("only on Linux"));
    }
}

#[test]
fn localized_help_is_headless_and_invalid_locale_fails() {
    for (language, heading) in [
        ("pt-BR", "Entenda sua máquina"),
        ("es", "Comprende tu equipo"),
    ] {
        let result = gui(&["--lang", language, "--help"]);
        assert!(result.status.success());
        assert!(String::from_utf8_lossy(&result.stdout).contains(heading));
    }
    assert_eq!(gui(&["--lang", "fr", "--help"]).status.code(), Some(2));
    assert_eq!(gui(&["--lang"]).status.code(), Some(2));
}
