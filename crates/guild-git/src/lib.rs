use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq)]
pub struct DiffStat {
    pub files_changed: u32,
    pub lines_added: u32,
    pub lines_removed: u32,
}

pub fn repo_root(path: &Path) -> Result<PathBuf, String> {
    let output = Command::new("git")
        .arg("rev-parse")
        .arg("--show-toplevel")
        .current_dir(path)
        .output()
        .map_err(|e| format!("Failed to run git: {}", e))?;

    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }

    let path_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(PathBuf::from(path_str))
}

pub fn diff_stat(repo: &Path, base_ref: &str) -> Result<DiffStat, String> {
    let output = Command::new("git")
        .arg("diff")
        .arg("--numstat")
        .arg(base_ref)
        .current_dir(repo)
        .output()
        .map_err(|e| format!("Failed to run git diff: {}", e))?;

    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut files_changed = 0;
    let mut lines_added = 0;
    let mut lines_removed = 0;

    for line in stdout.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 3 {
            files_changed += 1;
            if let Ok(add) = parts[0].parse::<u32>() {
                lines_added += add;
            }
            if let Ok(rem) = parts[1].parse::<u32>() {
                lines_removed += rem;
            }
        }
    }

    Ok(DiffStat {
        files_changed,
        lines_added,
        lines_removed,
    })
}

pub fn patch_text(repo: &Path, base_ref: &str) -> Result<String, String> {
    let output = Command::new("git")
        .arg("diff")
        .arg(base_ref)
        .current_dir(repo)
        .output()
        .map_err(|e| format!("Failed to run git diff patch: {}", e))?;

    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}
