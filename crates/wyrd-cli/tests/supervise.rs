//! Process-level contract for `wyrd supervise`: the wait-status
//! mapping that service managers key their restart policy on. The
//! child is a shell stub; no drive, keystore, or manager is involved.
//! The pure clauses are pinned in `commands/supervise.rs` unit tests;
//! here the built binary proves the argv shape and the real exit
//! statuses, including signal death.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_wyrd"))
        .args(args)
        .output()
        .expect("the wyrd binary runs")
}

fn supervise(status: &str, posture: &Path, timeout: &str, child: &[&str]) -> Output {
    let mut args = vec![
        "supervise",
        "--restart-status",
        status,
        "--posture-path",
        posture.to_str().expect("scratch path is UTF-8"),
        "--readiness-timeout",
        timeout,
        "--",
    ];
    args.extend_from_slice(child);
    run(&args)
}

fn code(output: &Output) -> i32 {
    output
        .status
        .code()
        .expect("a mapped exit code, never a signal")
}

fn scratch(label: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("wyrd-supervise-cli-{}-{label}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

#[test]
fn lock_code_is_terminal_under_both_policies() {
    let missing = scratch("terminal").join("no-posture");
    for (status, expected) in [("1", 78), ("0", 78)] {
        let out = supervise(status, &missing, "0", &["sh", "-c", "exit 78"]);
        assert_eq!(code(&out), expected, "{status}: {:?}", out);
    }
}

#[test]
fn every_other_end_maps_to_the_restart_status() {
    let missing = scratch("mapping").join("no-posture");
    for (status, expected) in [("1", 1), ("0", 0)] {
        for child in ["exit 0", "exit 3"] {
            let out = supervise(status, &missing, "0", &["sh", "-c", child]);
            assert_eq!(code(&out), expected, "{status} {child}: {:?}", out);
        }
    }
}

#[test]
fn signal_death_is_restart_worthy_not_128_plus_n() {
    let missing = scratch("signal").join("no-posture");
    for (status, expected) in [("1", 1), ("0", 0)] {
        let out = supervise(status, &missing, "0", &["sh", "-c", "kill -KILL $$"]);
        assert_eq!(code(&out), expected, "{status}: {:?}", out);
    }
}

#[test]
fn readiness_is_a_log_line_and_never_changes_the_exit() {
    let dir = scratch("readiness");
    let fresh = dir.join("vault.posture");
    std::fs::write(&fresh, b"{}").expect("mtime is all that is read");
    let out = supervise("1", &fresh, "30", &["sh", "-c", "sleep 2; exit 0"]);
    assert_eq!(code(&out), 1, "{out:?}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("wyrd-supervise: ready (posture fresh at"),
        "a fresh sidecar logs ready: {stdout}"
    );

    let out = supervise(
        "1",
        &dir.join("missing.posture"),
        "1",
        &["sh", "-c", "sleep 3"],
    );
    assert_eq!(code(&out), 1, "{out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("supervising without a readiness line"),
        "a missing sidecar warns after the bound: {stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn malformed_invocations_exit_usage() {
    // No command after `--`, and a restart status outside 0|1.
    assert_eq!(code(&run(&["supervise", "--restart-status", "1"])), 2);
    let out = run(&[
        "supervise",
        "--restart-status",
        "2",
        "--posture-path",
        "/tmp/no-posture",
        "--",
        "sh",
        "-c",
        "exit 0",
    ]);
    assert_eq!(code(&out), 2, "{out:?}");
}
