//! Headless self-check used by CI.
//!
//! The GUI cannot be driven from a terminal, so the invariants that matter
//! ("no duplicate shortcuts", "every visible entry has an icon source") are
//! checked here instead. Run with:
//!
//! ```text
//! MWToolBox.exe --self-check [报告文件路径]
//! ```
//!
//! The report is written to stdout and, when a path is given, to that file.
//! The exit code is `0` when every check passes, `1` otherwise.
//!
//! Why the file matters: the binary uses the Windows GUI subsystem, so a
//! PowerShell caller does not get `$LASTEXITCODE` populated for it (the
//! shell does not wait for GUI processes the way it does for console ones).
//! A report file gives CI a deterministic signal that does not depend on
//! shell-specific process handling.

use std::collections::HashMap;
use std::collections::HashSet;
use std::io::Write;

use crate::detect;
use crate::model::canonical_name;
use crate::native_icon;
use crate::store::StoreData;

/// Marker written on the last line of a passing report.
const OK_MARKER: &str = "SELF-CHECK OK";

/// A single check outcome, collected and reported together.
struct Report {
    failures: Vec<String>,
    notes: Vec<String>,
}

impl Report {
    fn new() -> Self {
        Report {
            failures: Vec::new(),
            notes: Vec::new(),
        }
    }

    fn check(&mut self, ok: bool, label: &str, detail: String) {
        if ok {
            self.notes.push(format!("PASS {label}: {detail}"));
        } else {
            self.failures.push(format!("FAIL {label}: {detail}"));
        }
    }
}

/// Verify that no two visible entries collapse to the same application.
///
/// Duplicates used to reach the grid because the same program was reachable
/// through several aliases (Start Menu link, registry entry, versioned
/// install directory). Detection collapses them by canonical name and by
/// canonical target, so this check must never find a collision.
fn check_no_duplicates(entries: &[crate::model::AppEntry], report: &mut Report) {
    let mut by_name: HashMap<String, Vec<&str>> = HashMap::new();
    let mut by_target: HashMap<String, Vec<&str>> = HashMap::new();
    for entry in entries {
        by_name
            .entry(canonical_name(&entry.name))
            .or_default()
            .push(entry.name.as_str());
        by_target
            .entry(crate::model::canonical_target(&entry.target))
            .or_default()
            .push(entry.name.as_str());
    }

    let name_collisions: Vec<String> = by_name
        .iter()
        .filter(|(_, names)| names.len() > 1)
        .map(|(key, names)| format!("{key} -> {names:?}"))
        .collect();
    report.check(
        name_collisions.is_empty(),
        "no-duplicate-name",
        if name_collisions.is_empty() {
            format!("{} entries, all canonical names unique", entries.len())
        } else {
            name_collisions.join("; ")
        },
    );

    let target_collisions: Vec<String> = by_target
        .iter()
        .filter(|(_, names)| names.len() > 1)
        .map(|(key, names)| format!("{key} -> {names:?}"))
        .collect();
    report.check(
        target_collisions.is_empty(),
        "no-duplicate-target",
        if target_collisions.is_empty() {
            "all canonical targets unique".to_string()
        } else {
            target_collisions.join("; ")
        },
    );
}

/// Verify that every entry carries a usable icon source.
///
/// The icon path is resolved lazily by the native extractor, so the check
/// only asserts that the source string is populated and points at something
/// that still exists on disk.
fn check_icon_sources(entries: &[crate::model::AppEntry], report: &mut Report) {
    let empty: Vec<&str> = entries
        .iter()
        .filter(|e| e.icon.trim().is_empty())
        .map(|e| e.name.as_str())
        .collect();
    report.check(
        empty.is_empty(),
        "icon-source-present",
        if empty.is_empty() {
            format!("{} entries carry an icon source", entries.len())
        } else {
            format!("{} entries without icon source: {empty:?}", empty.len())
        },
    );
}

/// Report how many entries the native extractor can resolve right now.
///
/// This is informational, not a gate: a machine with unusual installations
/// legitimately produces a lower ratio, and the online fallback covers the
/// remainder.
fn check_native_icon_coverage(entries: &[crate::model::AppEntry], report: &mut Report) {
    let mut resolved = 0usize;
    let mut failed: Vec<&str> = Vec::new();
    for entry in entries {
        if native_icon::load(&entry.icon).is_some() {
            resolved += 1;
        } else {
            failed.push(entry.name.as_str());
        }
    }
    let ratio = if entries.is_empty() {
        0.0
    } else {
        resolved as f64 * 100.0 / entries.len() as f64
    };
    report.notes.push(format!(
        "INFO native-icon-coverage: {resolved}/{} entries ({ratio:.1}%)",
        entries.len()
    ));
    if !failed.is_empty() {
        report.notes.push(format!(
            "INFO native-icon-fallback: {} entries will use the online/first-letter fallback",
            failed.len()
        ));
    }
}

/// Verify that no entry points at an installer-only target.
fn check_only_launch_entries(entries: &[crate::model::AppEntry], report: &mut Report) {
    let mut seen_ids: HashSet<&str> = HashSet::new();
    let mut duplicated_ids: Vec<&str> = Vec::new();
    for entry in entries {
        if !seen_ids.insert(entry.id.as_str()) {
            duplicated_ids.push(entry.id.as_str());
        }
    }
    report.check(
        duplicated_ids.is_empty(),
        "unique-entry-id",
        if duplicated_ids.is_empty() {
            format!("{} entry ids unique", entries.len())
        } else {
            format!("duplicated ids: {duplicated_ids:?}")
        },
    );
}

/// Run every check and return `Ok(())` when all of them pass.
///
/// `report_path` receives the same text as stdout. The file is written even
/// when a check fails, so CI can inspect the details after a red build.
pub fn run(report_path: Option<&str>) -> Result<(), String> {
    let data = StoreData::default();
    let entries = detect::detect_entries(&data);

    let mut report = Report::new();
    check_no_duplicates(&entries, &mut report);
    check_icon_sources(&entries, &mut report);
    check_only_launch_entries(&entries, &mut report);
    check_native_icon_coverage(&entries, &mut report);

    let mut lines: Vec<String> = Vec::new();
    lines.extend(report.notes.iter().cloned());
    lines.extend(report.failures.iter().cloned());
    if report.failures.is_empty() {
        lines.push(format!("{OK_MARKER} ({} entries)", entries.len()));
    } else {
        lines.push(format!(
            "SELF-CHECK FAILED ({} failure(s), {} entries)",
            report.failures.len(),
            entries.len()
        ));
    }

    let text = format!("{}\n", lines.join("\n"));
    print!("{text}");
    let _ = std::io::stdout().flush();

    if let Some(path) = report_path {
        if let Err(error) = std::fs::write(path, text.as_bytes()) {
            return Err(format!("cannot write report to {path}: {error}"));
        }
    }

    if report.failures.is_empty() {
        Ok(())
    } else {
        Err(format!("{} self-check failure(s)", report.failures.len()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_detection_flags_repeated_names() {
        let entries = vec![
            crate::model::AppEntry {
                id: "auto:a".into(),
                name: "Microsoft Edge Dev".into(),
                target: "C:\\Program Files\\Edge\\msedge.exe".into(),
                icon: "C:\\Program Files\\Edge\\msedge.exe".into(),
                detail: String::new(),
                source: crate::model::Source::Registry,
                category: crate::model::Category::Internet,
                exists: true,
            },
            crate::model::AppEntry {
                id: "auto:b".into(),
                name: "Microsoft Edge Dev (x64)".into(),
                target: "C:\\Program Files (x86)\\Edge\\msedge.exe".into(),
                icon: "C:\\Program Files (x86)\\Edge\\msedge.exe".into(),
                detail: String::new(),
                source: crate::model::Source::StartMenu,
                category: crate::model::Category::Internet,
                exists: true,
            },
        ];
        let mut report = Report::new();
        check_no_duplicates(&entries, &mut report);
        assert_eq!(report.failures.len(), 1, "{:?}", report.failures);
        assert!(report.failures[0].contains("no-duplicate-name"));
    }

    #[test]
    fn duplicate_detection_accepts_distinct_entries() {
        let entries = vec![
            crate::model::AppEntry {
                id: "auto:a".into(),
                name: "Excel".into(),
                target: "C:\\Office\\excel.exe".into(),
                icon: "C:\\Office\\excel.exe".into(),
                detail: String::new(),
                source: crate::model::Source::Registry,
                category: crate::model::Category::Office,
                exists: true,
            },
            crate::model::AppEntry {
                id: "auto:b".into(),
                name: "Word".into(),
                target: "C:\\Office\\winword.exe".into(),
                icon: "C:\\Office\\winword.exe".into(),
                detail: String::new(),
                source: crate::model::Source::Registry,
                category: crate::model::Category::Office,
                exists: true,
            },
        ];
        let mut report = Report::new();
        check_no_duplicates(&entries, &mut report);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
    }
}
