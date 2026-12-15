//! Validate API patch coverage identically in native and browser clients.
use crate::domain::*;
use anyhow::{Context, Result};
use serde_json::Value;

pub fn parse_file(value: Value) -> Result<ChangedFile> {
    let path = value["filename"]
        .as_str()
        .context("file missing filename")?
        .to_string();
    let patch = value["patch"].as_str().map(str::to_string);
    let status = value["status"].as_str().unwrap_or("unknown").to_string();
    let additions = value["additions"]
        .as_u64()
        .context("file missing valid additions count")?;
    let deletions = value["deletions"]
        .as_u64()
        .context("file missing valid deletions count")?;
    let (lines, coverage) = match &patch {
        Some(patch) => match parse_patch(patch) {
            Ok(lines) => {
                let added = lines.iter().filter(|l| l.kind == LineKind::Added).count() as u64;
                let removed = lines.iter().filter(|l| l.kind == LineKind::Removed).count() as u64;
                if additions != added || deletions != removed {
                    (
                        Vec::new(),
                        PatchCoverage::Invalid {
                            reason: "patch line counts do not match GitHub metadata".into(),
                        },
                    )
                } else {
                    (lines, PatchCoverage::Complete)
                }
            }
            Err(e) => (
                Vec::new(),
                PatchCoverage::Invalid {
                    reason: format!("incomplete/unrecognized patch ({e})"),
                },
            ),
        },
        None if status == "renamed" && additions == 0 && deletions == 0 => {
            (Vec::new(), PatchCoverage::RenameMetadata)
        }
        None => (Vec::new(), PatchCoverage::Missing),
    };
    Ok(ChangedFile {
        path,
        previous_path: value["previous_filename"].as_str().map(str::to_string),
        status,
        additions,
        deletions,
        patch,
        lines,
        coverage,
        review_lines: None,
    })
}
