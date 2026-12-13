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

#[test]
fn sample_rejects_invalid_counts() {
    for args in [
        ["sample", "0"],
        ["sample", "61"],
        ["sample", "bad"],
        ["sample", "-1"],
    ] {
        let output = copperlid(&args);
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).contains("--help"));
    }
    assert_eq!(copperlid(&["sample", "1", "extra"]).status.code(), Some(2));
}

#[test]
#[cfg(target_os = "linux")]
fn native_sample_is_finite() {
    let output = copperlid(&["sample"]);
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(text.matches("SAMPLE 1/1").count(), 1);
    assert!(text.contains("CPU total:"));
    assert!(text.contains("RAM total:") || text.contains("RAM and swap: Unavailable"));
    assert!(!text.contains("SAMPLE 2/"));
    assert!(text.contains("DISK I/O"));
    assert!(text.contains("NETWORK"));
}

#[test]
#[cfg(not(target_os = "linux"))]
fn native_sample_reports_unsupported_platform() {
    let output = copperlid(&["sample"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("only on Linux"));
}

#[test]
fn volumes_rejects_extra_arguments() {
    assert_eq!(copperlid(&["volumes", "extra"]).status.code(), Some(2));
}

#[test]
#[cfg(target_os = "linux")]
fn native_volumes_query_succeeds() {
    let output = copperlid(&["volumes"]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("Local filesystem capacity"));
}

#[test]
#[cfg(not(target_os = "linux"))]
fn native_volumes_reports_unsupported_platform() {
    let output = copperlid(&["volumes"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("only on Linux"));
}

#[test]
fn processes_reject_invalid_arguments() {
    for args in [
        &["processes", "bad"][..],
        &["processes", "pid", ""][..],
        &["tree", "extra"][..],
    ] {
        assert_eq!(copperlid(args).status.code(), Some(2));
    }
}

#[test]
#[cfg(target_os = "linux")]
fn native_processes_and_tree_are_finite() {
    let output = copperlid(&["processes", "pid", "1"]);
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("PID PPID UID STATE CPU% RSS_BYTES AGE_SECONDS NAME"));
    assert!(text.contains("Matching:"));
    let output = copperlid(&["tree"]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("Process tree"));
}

#[test]
#[cfg(not(target_os = "linux"))]
fn native_processes_and_tree_report_unsupported_platform() {
    for cmd in ["processes", "tree"] {
        let output = copperlid(&[cmd]);
        assert_eq!(output.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&output.stderr).contains("only on Linux"));
    }
}

#[test]
fn monitor_rejects_invalid_arguments() {
    for args in [
        &["monitor", "0"][..],
        &["monitor", "61"][..],
        &["monitor", "bad"][..],
        &["monitor", "1", "bad"][..],
        &["monitor", "--json", "1"][..],
    ] {
        assert_eq!(copperlid(args).status.code(), Some(2));
    }
}

#[test]
#[cfg(target_os = "linux")]
fn native_monitor_text_and_json_are_finite() {
    let output = copperlid(&["monitor"]);
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(text.matches("SAMPLE 1/1").count(), 1);
    assert!(
        text.contains("PID PPID UID STATE CPU% RSS_BYTES AGE_SECONDS NAME")
            || text.contains("Processes: Unavailable")
    );
    let output = copperlid(&["monitor", "1", "--json"]);
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(text.lines().count(), 1);
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["sequence"], 1);
    assert_eq!(value["processes_requested"], true);
    assert!(value.get("cpu").is_some());
    assert!(value.get("processes").is_some());
}

#[test]
#[cfg(not(target_os = "linux"))]
fn native_monitor_reports_unsupported_platform() {
    let output = copperlid(&["monitor", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("only on Linux"));
}

#[test]
fn tui_rejects_extra_arguments_and_noninteractive_input() {
    assert_eq!(copperlid(&["tui", "extra"]).status.code(), Some(2));
    let output = copperlid(&["tui"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(text.contains("interactive terminal") || text.contains("only on Linux"));
}
