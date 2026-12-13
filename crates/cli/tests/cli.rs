use std::process::Command;

fn copperlid(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_copperlid"))
        .args(args)
        .output()
        .expect("execute copperlid")
}

#[test]
fn help_succeeds() {
    let output = copperlid(&["--help"]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("Usage: copperlid"));
}

#[test]
fn version_succeeds() {
    let output = copperlid(&["--version"]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        concat!("copperlid ", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn invalid_arguments_fail() {
    for args in [&["invalid"][..], &["info", "extra"][..]] {
        let output = copperlid(args);
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).contains("--help"));
    }
}

#[test]
#[cfg(target_os = "linux")]
fn native_info_succeeds() {
    let output = copperlid(&["info"]);
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("Operating system:       linux"));
    assert!(text.contains("Total physical memory:"));
    assert!(text.contains("Distribution:"));
    assert!(text.contains("Logical CPUs (reported):"));
    assert!(text.contains("Total swap:"));
    assert!(text.contains("BLOCK DEVICES"));
}

#[test]
#[cfg(not(target_os = "linux"))]
fn native_info_reports_unsupported_platform() {
    let output = copperlid(&["info"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("only on Linux"));
}
