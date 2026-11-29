//! The CI path filters must name every input the gated checks read.
//! A docs-, config- or vendor-only change that omits a gate is
//! otherwise invisible until a later code change happens to run it.
//! This test reads the workflow YAML as text and pins each trigger leg.

use crate::contract_source::workspace_root;
use std::fs;

/// Inputs read at build or run time that the legacy triggers
/// (`crates/**`, `Cargo.*`, `nix/**`, `tests/**`, `.ngit/nix/**`,
/// `packaging/**`) do not cover on every gate. The list is shared:
/// every gate below triggers on all of them, so a change to one input
/// cannot silently miss a check.
const TRIGGER_INPUTS: &[&str] = &[
    ".cargo/config.toml",
    ".config/nextest.toml",
    ".ngit/release.yaml",
    ".pre-commit-config.yaml",
    "apps/desktop/**",
    "devenv.lock",
    "devenv.nix",
    "devenv.yaml",
    "docs/**",
    "gate.toml",
    "packaging/linux/md.enesis.wyrd.yaml",
    "packaging/macos/fileprovider/Sources/**",
    "vendor/**",
];

/// Workflow and its number of trigger legs: `rust` and `rust-slow`
/// have one each; `shell` and `nix` have a push and a pull_request leg.
const WORKFLOWS: &[(&str, usize)] = &[
    ("rust.yaml", 1),
    ("rust-slow.yaml", 1),
    ("shell.yaml", 2),
    ("nix.yaml", 2),
];

/// Collect the `paths:` lists from a workflow. A missing or extra leg
/// fails the caller's count check instead of silently skipping an
/// assertion. Comments inside a list are ignored.
fn trigger_paths(text: &str) -> Vec<Vec<String>> {
    let mut blocks: Vec<Vec<String>> = Vec::new();
    let mut open: Option<Vec<String>> = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed == "paths:" {
            open = Some(Vec::new());
            continue;
        }
        if let Some(paths) = open.as_mut() {
            if let Some(entry) = trimmed.strip_prefix("- ") {
                paths.push(entry.trim().trim_matches('"').to_owned());
            } else if !trimmed.is_empty() && !trimmed.starts_with('#') {
                blocks.push(open.take().expect("an open paths block"));
            }
        }
    }
    if let Some(paths) = open {
        blocks.push(paths);
    }
    blocks
}

#[test]
fn ci_triggers_cover_gated_inputs() {
    let dir = workspace_root().join(".ngit/nix/workflows");
    for (name, legs) in WORKFLOWS {
        let text = fs::read_to_string(dir.join(name))
            .unwrap_or_else(|error| panic!("{name} is readable: {error}"));
        let blocks = trigger_paths(&text);
        assert_eq!(
            blocks.len(),
            *legs,
            "{name} trigger legs changed; re-check the filter layout"
        );
        for (index, paths) in blocks.iter().enumerate() {
            for input in TRIGGER_INPUTS {
                assert!(
                    paths.iter().any(|path| path == input),
                    "{name} trigger leg {index} omits gated input {input}"
                );
            }
        }
    }
}
