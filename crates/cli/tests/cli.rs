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

#[test]
fn guides_are_localized_and_require_no_native_collection() {
    for (code, heading) in [
        ("en", "QUICK GUIDE"),
        ("pt-BR", "GUIA RÁPIDO"),
        ("es", "GUÍA RÁPIDA"),
    ] {
        let output = copperlid(&["guide", code]);
        assert!(output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains(heading));
    }
    assert!(copperlid(&["guide"]).status.success());
    assert_eq!(copperlid(&["guide", "fr"]).status.code(), Some(2));
}

#[test]
fn export_rejects_invalid_arguments() {
    for args in [
        &["export"][..],
        &["export", "xml"][..],
        &["export", "json", "0"][..],
        &["export", "csv", "61"][..],
        &["export", "csv", "1", "extra"][..],
    ] {
        let result = copperlid(args);
        assert_eq!(result.status.code(), Some(2));
        assert!(result.stdout.is_empty());
    }
}

#[test]
#[cfg(target_os = "linux")]
fn native_summary_exports_are_finite_and_machine_readable() {
    let result = copperlid(&["export", "json", "2"]);
    assert!(result.status.success());
    let text = String::from_utf8(result.stdout).unwrap();
    let values: Vec<serde_json::Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(values.len(), 2);
    for (index, value) in values.iter().enumerate() {
        let map = value.as_object().unwrap();
        assert_eq!(map.len(), 20);
        assert!(
            map.values()
                .all(|v| v.is_number() || v.is_boolean() || v.is_null())
        );
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["sequence"], (index + 1) as u64);
    }
    let result = copperlid(&["export", "csv"]);
    assert!(result.status.success());
    let text = String::from_utf8(result.stdout).unwrap();
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].starts_with("schema_version,sequence,"));
    assert_eq!(lines[1].split(',').count(), 20);
}

#[test]
#[cfg(not(target_os = "linux"))]
fn native_summary_export_reports_unsupported_without_partial_header() {
    for format in ["json", "csv"] {
        let result = copperlid(&["export", format]);
        assert_eq!(result.status.code(), Some(1));
        assert!(result.stdout.is_empty());
    }
}

#[test]
fn language_flag_localizes_help_guide_and_argument_errors() {
    for (code, help, guide, invalid) in [
        (
            "pt-BR",
            "Uso: copperlid",
            "GUIA RÁPIDO",
            "comando desconhecido",
        ),
        ("es", "Uso: copperlid", "GUÍA RÁPIDA", "comando desconocido"),
    ] {
        let output = copperlid(&["--lang", code, "--help"]);
        assert!(output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains(help));
        let output = copperlid(&["--lang", code, "guide"]);
        assert!(output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains(guide));
        let output = copperlid(&["--lang", code, "unknown"]);
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).contains(invalid));
    }
    let output = copperlid(&["--lang", "es", "guide", "en"]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("QUICK GUIDE"));
    for args in [&["--lang"][..], &["--lang", "fr", "--help"][..]] {
        let output = copperlid(args);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
    }
}

#[test]
#[cfg(target_os = "linux")]
fn localized_text_and_machine_readable_exports() {
    let output = copperlid(&["--lang", "pt-BR", "info"]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("Sistema operacional:"));
    let output = copperlid(&["--lang", "es", "sample", "1"]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("MUESTRA 1/1"));
    let output = copperlid(&["--lang", "pt-BR", "export", "json"]);
    assert!(output.status.success());
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json.as_object().unwrap().len(), 20);
    assert_eq!(json["schema_version"], 1);
    assert!(
        json.as_object()
            .unwrap()
            .values()
            .all(|v| v.is_number() || v.is_null() || v.is_boolean())
    );
    let output = copperlid(&["--lang", "es", "export", "csv"]);
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        text.lines().next().unwrap(),
        copperlid_presentation::export::COLUMNS.join(",")
    );
    let output = copperlid(&["--lang", "pt-BR", "monitor", "1", "--json"]);
    assert!(output.status.success());
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["schema_version"], 1);
    assert!(json.get("cpu").is_some());
}
