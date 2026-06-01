use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use guild_core::{
    CheckResult, CheckStatus, VerificationEnvironment, VerificationResult, VerificationVerdict,
};
use guild_git::{diff_stat, patch_text, repo_root};
use guild_spec::BountySpec;

fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str == ".git"
            || name_str == "target"
            || name_str == ".guild"
            || name_str == "node_modules"
        {
            continue;
        }
        let src_path = entry.path();
        let dst_path = dst.join(name);
        if ty.is_dir() {
            copy_dir_all(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

fn get_host_uid_gid() -> String {
    #[cfg(unix)]
    {
        let uid = Command::new("id")
            .arg("-u")
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_else(|_| "1000".to_string());
        let gid = Command::new("id")
            .arg("-g")
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_else(|_| "1000".to_string());
        format!("{}:{}", uid, gid)
    }
    #[cfg(not(unix))]
    {
        "1000:1000".to_string()
    }
}

pub fn verify_local(bounty_path: &Path, base_ref: &str) -> Result<VerificationResult, String> {
    // Print host warning
    eprintln!("Warning: Local mode executes commands on the host and is not security-isolated.");

    // 1. Parse and validate bounty spec
    let content = fs::read_to_string(bounty_path)
        .map_err(|e| format!("Failed to read bounty file: {}", e))?;
    let spec = BountySpec::parse_yaml(&content)
        .map_err(|e| format!("Bounty spec parsing failed: {}", e))?;
    spec.validate()?;

    let spec_hash = spec.compute_spec_hash()?;
    let global_id = format!("sha256:{}", spec_hash);

    // 2. Locate git root
    let repo_dir = repo_root(bounty_path.parent().unwrap_or(Path::new(".")))?;

    // 3. Set up directory structures
    let guild_dir = repo_dir.join(".guild");
    let artifacts_dir = guild_dir.join("artifacts");
    fs::create_dir_all(&artifacts_dir)
        .map_err(|e| format!("Failed to create guild directories: {}", e))?;

    let mut checks = Vec::new();
    let mut test_log_content = Vec::new();
    let mut overall_verdict = VerificationVerdict::Pass;

    // 4. Run test commands
    for test in &spec.acceptance_criteria.tests {
        let start = Instant::now();
        let timeout = Duration::from_secs(test.timeout_seconds as u64);

        // Run command via system shell
        #[cfg(unix)]
        let mut cmd = {
            let mut c = Command::new("sh");
            c.arg("-c").arg(&test.command);
            c
        };
        #[cfg(windows)]
        let mut cmd = {
            let mut c = Command::new("cmd");
            c.arg("/C").arg(&test.command);
            c
        };

        cmd.current_dir(&repo_dir);

        let check_res = match run_with_timeout(cmd, timeout) {
            Ok((status, output)) => {
                test_log_content.extend_from_slice(&output);
                let duration = start.elapsed().as_millis();

                if status.success() {
                    CheckResult {
                        r#type: "tests_pass".to_string(),
                        status: CheckStatus::Pass,
                        duration_ms: duration,
                        lines_changed: None,
                        files_changed: None,
                        error: None,
                    }
                } else {
                    overall_verdict = VerificationVerdict::Fail;
                    CheckResult {
                        r#type: "tests_pass".to_string(),
                        status: CheckStatus::Fail,
                        duration_ms: duration,
                        lines_changed: None,
                        files_changed: None,
                        error: Some(format!("Exit code: {:?}", status.code())),
                    }
                }
            }
            Err(e) => {
                let duration = start.elapsed().as_millis();
                overall_verdict = VerificationVerdict::Fail;
                CheckResult {
                    r#type: "tests_pass".to_string(),
                    status: CheckStatus::Fail,
                    duration_ms: duration,
                    lines_changed: None,
                    files_changed: None,
                    error: Some(e),
                }
            }
        };

        checks.push(check_res.clone());

        // Halt on first required check failure
        if check_res.status == CheckStatus::Fail {
            break;
        }
    }

    // Write test log artifact
    let test_log_path = artifacts_dir.join("test.log");
    fs::write(&test_log_path, &test_log_content)
        .map_err(|e| format!("Failed to write test log: {}", e))?;

    // 5. Run diff_limit checks (only if tests haven't failed yet, or run anyway)
    if overall_verdict == VerificationVerdict::Pass {
        let diff_start = Instant::now();
        match diff_stat(&repo_dir, base_ref) {
            Ok(stat) => {
                let mut check_status = CheckStatus::Pass;
                let mut err_msg = None;

                if let Some(ref diff_limit) = spec.acceptance_criteria.diff_limit {
                    if let Some(max_f) = diff_limit.max_files {
                        if stat.files_changed > max_f {
                            check_status = CheckStatus::Fail;
                            overall_verdict = VerificationVerdict::Fail;
                            err_msg = Some(format!(
                                "Diff limit exceeded: {} files changed, max allowed is {}",
                                stat.files_changed, max_f
                            ));
                        }
                    }
                    if check_status == CheckStatus::Pass {
                        if let Some(max_a) = diff_limit.max_lines_added {
                            if stat.lines_added > max_a {
                                check_status = CheckStatus::Fail;
                                overall_verdict = VerificationVerdict::Fail;
                                err_msg = Some(format!(
                                    "Diff limit exceeded: {} lines added, max allowed is {}",
                                    stat.lines_added, max_a
                                ));
                            }
                        }
                    }
                    if check_status == CheckStatus::Pass {
                        if let Some(max_r) = diff_limit.max_lines_removed {
                            if stat.lines_removed > max_r {
                                check_status = CheckStatus::Fail;
                                overall_verdict = VerificationVerdict::Fail;
                                err_msg = Some(format!(
                                    "Diff limit exceeded: {} lines removed, max allowed is {}",
                                    stat.lines_removed, max_r
                                ));
                            }
                        }
                    }
                }

                checks.push(CheckResult {
                    r#type: "diff_limit".to_string(),
                    status: check_status,
                    duration_ms: diff_start.elapsed().as_millis(),
                    lines_changed: Some(stat.lines_added + stat.lines_removed),
                    files_changed: Some(stat.files_changed),
                    error: err_msg,
                });
            }
            Err(e) => {
                overall_verdict = VerificationVerdict::Fail;
                checks.push(CheckResult {
                    r#type: "diff_limit".to_string(),
                    status: CheckStatus::Fail,
                    duration_ms: diff_start.elapsed().as_millis(),
                    lines_changed: None,
                    files_changed: None,
                    error: Some(format!("Failed to retrieve git diff: {}", e)),
                });
            }
        }
    }

    // 6. Write diff summary
    let diff_summary_path = artifacts_dir.join("diff.txt");
    let patch = patch_text(&repo_dir, base_ref).unwrap_or_default();
    fs::write(&diff_summary_path, patch)
        .map_err(|e| format!("Failed to write diff patch: {}", e))?;

    // 7. Write risk note placeholder
    let risk_note_path = artifacts_dir.join("risk.md");
    let risk_note_content = r#"# Risk Note

No agent-written risk note was provided.

This placeholder was generated by guild verify --local.
"#;
    fs::write(&risk_note_path, risk_note_content)
        .map_err(|e| format!("Failed to write risk note: {}", e))?;

    // 8. Create VerificationResult object
    let mut artifacts = HashMap::new();
    artifacts.insert(
        "test_log".to_string(),
        format!(
            "artifacts/{}",
            test_log_path.file_name().unwrap().to_string_lossy()
        ),
    );
    artifacts.insert(
        "diff_summary".to_string(),
        format!(
            "artifacts/{}",
            diff_summary_path.file_name().unwrap().to_string_lossy()
        ),
    );
    artifacts.insert(
        "risk_note".to_string(),
        format!(
            "artifacts/{}",
            risk_note_path.file_name().unwrap().to_string_lossy()
        ),
    );

    let environment = VerificationEnvironment {
        runner: "host".to_string(),
        image: None,
        image_source: None,
        network: "host".to_string(),
        user: get_host_uid_gid(),
        cpu_limit: "host".to_string(),
        memory_limit: "host".to_string(),
        read_only_root: false,
        privileged: true,
    };

    let result = VerificationResult {
        bounty_id: spec.bounty.id,
        issue_ref: spec.bounty.issue_ref,
        bounty_spec_hash: format!("sha256:{}", spec_hash),
        bounty_global_id: global_id,
        verification_mode: "local".to_string(),
        environment,
        verdict: overall_verdict,
        checks,
        optional_checks: Vec::new(),
        artifacts,
    };

    // Serialize result to file
    let result_json = serde_json::to_string_pretty(&result)
        .map_err(|e| format!("Failed to serialize verification result: {}", e))?;
    fs::write(guild_dir.join("verification-result.json"), result_json)
        .map_err(|e| format!("Failed to write verification result: {}", e))?;

    Ok(result)
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct DoctorReport {
    pub git_available: bool,
    pub docker_available: bool,
    pub podman_available: bool,
    pub daemon_running: bool,
    pub hello_world_ok: bool,
    pub can_write_artifact: bool,
    pub can_write_workspace_copy: bool,
    pub warnings: Vec<String>,
}

pub fn run_doctor() -> DoctorReport {
    let git_available = Command::new("git").arg("--version").output().is_ok();
    let docker_available = Command::new("docker").arg("--version").output().is_ok();
    let podman_available = Command::new("podman").arg("--version").output().is_ok();

    let mut daemon_running = false;
    let mut hello_world_ok = false;
    let mut warnings = Vec::new();

    if docker_available {
        let docker_info = Command::new("docker").arg("info").output();
        if let Ok(output) = docker_info {
            if output.status.success() {
                daemon_running = true;
            }
        }
    } else if podman_available {
        let podman_info = Command::new("podman").arg("info").output();
        if let Ok(output) = podman_info {
            if output.status.success() {
                daemon_running = true;
            }
        }
    }

    if daemon_running {
        let cmd_name = if docker_available { "docker" } else { "podman" };
        let run_hello = Command::new(cmd_name)
            .arg("run")
            .arg("--rm")
            .arg("hello-world")
            .output();
        if let Ok(output) = run_hello {
            if output.status.success() {
                hello_world_ok = true;
            } else {
                warnings.push(format!(
                    "Hello-world container run failed: {}",
                    String::from_utf8_lossy(&output.stderr)
                ));
            }
        }
    } else {
        warnings.push("Container daemon is not running or not accessible. Sandbox verification requires access to Docker or Podman. Note: Docker daemon access may be equivalent to elevated host privileges.".to_string());
    }

    let mut can_write_artifact = false;
    let mut can_write_workspace_copy = false;
    if let Ok(repo_dir) = repo_root(Path::new(".")) {
        let test_art = repo_dir
            .join(".guild")
            .join("artifacts")
            .join(".write-test");
        if fs::write(&test_art, "test").is_ok() {
            can_write_artifact = true;
            let _ = fs::remove_file(test_art);
        }
        let test_copy = repo_dir
            .join(".guild")
            .join("sandbox")
            .join("worktree-copy")
            .join(".write-test");
        let _ = fs::create_dir_all(
            repo_dir
                .join(".guild")
                .join("sandbox")
                .join("worktree-copy"),
        );
        if fs::write(&test_copy, "test").is_ok() {
            can_write_workspace_copy = true;
            let _ = fs::remove_file(test_copy);
        }
    }

    DoctorReport {
        git_available,
        docker_available,
        podman_available,
        daemon_running,
        hello_world_ok,
        can_write_artifact,
        can_write_workspace_copy,
        warnings,
    }
}

pub fn verify_sandbox(
    bounty_path: &Path,
    base_ref: &str,
    sandbox_user: Option<&str>,
) -> Result<VerificationResult, String> {
    let doc = run_doctor();
    if !doc.docker_available && !doc.podman_available {
        return Err(
            "Neither Docker nor Podman is available. Cannot run sandbox verification.".to_string(),
        );
    }
    let container_cmd = if doc.docker_available {
        "docker"
    } else {
        "podman"
    };

    let content = fs::read_to_string(bounty_path)
        .map_err(|e| format!("Failed to read bounty file: {}", e))?;
    let spec = BountySpec::parse_yaml(&content)
        .map_err(|e| format!("Bounty spec parsing failed: {}", e))?;
    spec.validate()?;

    let spec_hash = spec.compute_spec_hash()?;
    let global_id = format!("sha256:{}", spec_hash);

    let repo_dir = repo_root(bounty_path.parent().unwrap_or(Path::new(".")))?;

    let guild_dir = repo_dir.join(".guild");
    let sandbox_dir = guild_dir.join("sandbox");
    let temp_clone_dir = sandbox_dir.join("worktree-copy");

    // Clean up old run copy
    if temp_clone_dir.exists() {
        let _ = fs::remove_dir_all(&temp_clone_dir);
    }
    fs::create_dir_all(&temp_clone_dir)
        .map_err(|e| format!("Failed to create sandbox temp directory: {}", e))?;

    // Copy original repository files to avoid contamination
    copy_dir_all(&repo_dir, &temp_clone_dir)
        .map_err(|e| format!("Failed to copy workspace to sandbox worktree: {}", e))?;

    let artifacts_dir = guild_dir.join("artifacts");
    fs::create_dir_all(&artifacts_dir)
        .map_err(|e| format!("Failed to create guild directories: {}", e))?;

    let (image, image_source) = match spec.verification.sandbox.image.as_ref() {
        Some(img) => {
            if img.contains(":latest") || !img.contains(':') {
                eprintln!("Warning: Using 'latest' image tag is not recommended for attestation-grade verification.");
            }
            (img.clone(), "explicit".to_string())
        }
        None => {
            let detected = if repo_dir.join("Cargo.toml").exists() {
                "rust:1.87-slim".to_string()
            } else if repo_dir.join("package.json").exists() {
                "node:20-slim".to_string()
            } else if repo_dir.join("requirements.txt").exists()
                || repo_dir.join("setup.py").exists()
            {
                "python:3.11-slim".to_string()
            } else {
                "ubuntu:22.04".to_string()
            };
            (detected, "auto_detected".to_string())
        }
    };

    let user = match sandbox_user {
        Some(u) => u.to_string(),
        None => get_host_uid_gid(),
    };

    let mut checks = Vec::new();
    let mut test_log_content = Vec::new();
    let mut overall_verdict = VerificationVerdict::Pass;

    for test in &spec.acceptance_criteria.tests {
        let start = Instant::now();
        let timeout = Duration::from_secs(test.timeout_seconds as u64);

        let mut cmd = Command::new(container_cmd);
        cmd.arg("run").arg("--rm");

        match spec.verification.sandbox.network.as_str() {
            "none" => {
                cmd.arg("--network").arg("none");
            }
            "limited" | "full" => {}
            _ => {}
        }

        if spec.verification.sandbox.read_only_root {
            cmd.arg("--read-only");
            cmd.arg("--tmpfs").arg("/tmp");
        }

        if !spec.verification.sandbox.cpu_limit.is_empty() {
            cmd.arg("--cpus").arg(&spec.verification.sandbox.cpu_limit);
        }
        if !spec.verification.sandbox.memory_limit.is_empty() {
            cmd.arg("--memory")
                .arg(&spec.verification.sandbox.memory_limit);
        }

        let temp_clone_dir_str = temp_clone_dir.to_string_lossy();
        cmd.arg("-v")
            .arg(format!("{}:/workspace:rw", temp_clone_dir_str));
        cmd.arg("-w").arg("/workspace");
        cmd.arg("--user").arg(&user);

        cmd.arg(&image);
        cmd.arg("sh").arg("-c").arg(&test.command);

        let check_res = match run_with_timeout(cmd, timeout) {
            Ok((status, output)) => {
                test_log_content.extend_from_slice(&output);
                let duration = start.elapsed().as_millis();

                if status.success() {
                    CheckResult {
                        r#type: "tests_pass".to_string(),
                        status: CheckStatus::Pass,
                        duration_ms: duration,
                        lines_changed: None,
                        files_changed: None,
                        error: None,
                    }
                } else {
                    overall_verdict = VerificationVerdict::Fail;
                    CheckResult {
                        r#type: "tests_pass".to_string(),
                        status: CheckStatus::Fail,
                        duration_ms: duration,
                        lines_changed: None,
                        files_changed: None,
                        error: Some(format!("Exit code: {:?}", status.code())),
                    }
                }
            }
            Err(e) => {
                let duration = start.elapsed().as_millis();
                overall_verdict = VerificationVerdict::Fail;
                CheckResult {
                    r#type: "tests_pass".to_string(),
                    status: CheckStatus::Fail,
                    duration_ms: duration,
                    lines_changed: None,
                    files_changed: None,
                    error: Some(e),
                }
            }
        };

        checks.push(check_res.clone());

        if check_res.status == CheckStatus::Fail {
            break;
        }
    }

    let test_log_path = artifacts_dir.join("test.log");
    fs::write(&test_log_path, &test_log_content)
        .map_err(|e| format!("Failed to write test log: {}", e))?;

    if overall_verdict == VerificationVerdict::Pass {
        let diff_start = Instant::now();
        match diff_stat(&repo_dir, base_ref) {
            Ok(stat) => {
                let mut check_status = CheckStatus::Pass;
                let mut err_msg = None;

                if let Some(ref diff_limit) = spec.acceptance_criteria.diff_limit {
                    if let Some(max_f) = diff_limit.max_files {
                        if stat.files_changed > max_f {
                            check_status = CheckStatus::Fail;
                            overall_verdict = VerificationVerdict::Fail;
                            err_msg = Some(format!(
                                "Diff limit exceeded: {} files changed, max allowed is {}",
                                stat.files_changed, max_f
                            ));
                        }
                    }
                    if check_status == CheckStatus::Pass {
                        if let Some(max_a) = diff_limit.max_lines_added {
                            if stat.lines_added > max_a {
                                check_status = CheckStatus::Fail;
                                overall_verdict = VerificationVerdict::Fail;
                                err_msg = Some(format!(
                                    "Diff limit exceeded: {} lines added, max allowed is {}",
                                    stat.lines_added, max_a
                                ));
                            }
                        }
                    }
                    if check_status == CheckStatus::Pass {
                        if let Some(max_r) = diff_limit.max_lines_removed {
                            if stat.lines_removed > max_r {
                                check_status = CheckStatus::Fail;
                                overall_verdict = VerificationVerdict::Fail;
                                err_msg = Some(format!(
                                    "Diff limit exceeded: {} lines removed, max allowed is {}",
                                    stat.lines_removed, max_r
                                ));
                            }
                        }
                    }
                }

                checks.push(CheckResult {
                    r#type: "diff_limit".to_string(),
                    status: check_status,
                    duration_ms: diff_start.elapsed().as_millis(),
                    lines_changed: Some(stat.lines_added + stat.lines_removed),
                    files_changed: Some(stat.files_changed),
                    error: err_msg,
                });
            }
            Err(e) => {
                overall_verdict = VerificationVerdict::Fail;
                checks.push(CheckResult {
                    r#type: "diff_limit".to_string(),
                    status: CheckStatus::Fail,
                    duration_ms: diff_start.elapsed().as_millis(),
                    lines_changed: None,
                    files_changed: None,
                    error: Some(format!("Failed to retrieve git diff: {}", e)),
                });
            }
        }
    }

    let diff_summary_path = artifacts_dir.join("diff.txt");
    let patch = patch_text(&repo_dir, base_ref).unwrap_or_default();
    fs::write(&diff_summary_path, patch)
        .map_err(|e| format!("Failed to write diff patch: {}", e))?;

    let risk_note_path = artifacts_dir.join("risk.md");
    let risk_note_content = r#"# Risk Note

No agent-written risk note was provided.

This placeholder was generated by guild verify --sandbox.
"#;
    fs::write(&risk_note_path, risk_note_content)
        .map_err(|e| format!("Failed to write risk note: {}", e))?;

    let mut artifacts = HashMap::new();
    artifacts.insert(
        "test_log".to_string(),
        format!(
            "artifacts/{}",
            test_log_path.file_name().unwrap().to_string_lossy()
        ),
    );
    artifacts.insert(
        "diff_summary".to_string(),
        format!(
            "artifacts/{}",
            diff_summary_path.file_name().unwrap().to_string_lossy()
        ),
    );
    artifacts.insert(
        "risk_note".to_string(),
        format!(
            "artifacts/{}",
            risk_note_path.file_name().unwrap().to_string_lossy()
        ),
    );

    let environment = VerificationEnvironment {
        runner: container_cmd.to_string(),
        image: Some(image),
        image_source: Some(image_source),
        network: spec.verification.sandbox.network.clone(),
        user,
        cpu_limit: spec.verification.sandbox.cpu_limit.clone(),
        memory_limit: spec.verification.sandbox.memory_limit.clone(),
        read_only_root: spec.verification.sandbox.read_only_root,
        privileged: false,
    };

    let result = VerificationResult {
        bounty_id: spec.bounty.id,
        issue_ref: spec.bounty.issue_ref,
        bounty_spec_hash: format!("sha256:{}", spec_hash),
        bounty_global_id: global_id,
        verification_mode: "sandbox".to_string(),
        environment,
        verdict: overall_verdict,
        checks,
        optional_checks: Vec::new(),
        artifacts,
    };

    let result_json = serde_json::to_string_pretty(&result)
        .map_err(|e| format!("Failed to serialize verification result: {}", e))?;
    fs::write(guild_dir.join("verification-result.json"), result_json)
        .map_err(|e| format!("Failed to write verification result: {}", e))?;

    Ok(result)
}

fn run_with_timeout(
    mut cmd: Command,
    timeout: Duration,
) -> Result<(std::process::ExitStatus, Vec<u8>), String> {
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn process: {}", e))?;

    let mut child_stdout = child.stdout.take().ok_or("Failed to open stdout")?;
    let mut child_stderr = child.stderr.take().ok_or("Failed to open stderr")?;

    let stdout_handle = thread::spawn(move || {
        use std::io::Read;
        let mut buf = Vec::new();
        let _ = child_stdout.read_to_end(&mut buf);
        buf
    });

    let stderr_handle = thread::spawn(move || {
        use std::io::Read;
        let mut buf = Vec::new();
        let _ = child_stderr.read_to_end(&mut buf);
        buf
    });

    let (kill_tx, kill_rx) = mpsc::channel();
    let child_id = child.id();
    let watcher_thread = thread::spawn(move || {
        if kill_rx.recv_timeout(timeout).is_err() {
            let _ = Command::new("kill")
                .arg("-9")
                .arg(child_id.to_string())
                .output();
            true
        } else {
            false
        }
    });

    let status = child.wait();
    let _ = kill_tx.send(());
    let timed_out = watcher_thread.join().unwrap_or(false);

    if timed_out {
        return Err("Command timed out".to_string());
    }

    let status = status.map_err(|e| format!("Error waiting for process: {}", e))?;
    let mut output = stdout_handle.join().unwrap_or_default();
    let stderr_output = stderr_handle.join().unwrap_or_default();
    output.extend_from_slice(&stderr_output);

    Ok((status, output))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn setup_test_repo(name: &str) -> (PathBuf, PathBuf) {
        let repo_dir = PathBuf::from(format!("target/test_sandbox_{}", name));
        if repo_dir.exists() {
            let _ = fs::remove_dir_all(&repo_dir);
        }
        fs::create_dir_all(&repo_dir).unwrap();

        Command::new("git")
            .arg("init")
            .current_dir(&repo_dir)
            .output()
            .unwrap();
        Command::new("git")
            .arg("config")
            .arg("user.name")
            .arg("Test")
            .current_dir(&repo_dir)
            .output()
            .unwrap();
        Command::new("git")
            .arg("config")
            .arg("user.email")
            .arg("test@example.com")
            .current_dir(&repo_dir)
            .output()
            .unwrap();
        Command::new("git")
            .arg("commit")
            .arg("--allow-empty")
            .arg("-m")
            .arg("Initial commit")
            .current_dir(&repo_dir)
            .output()
            .unwrap();

        let bounty_dir = repo_dir.join(".github").join("bounties");
        fs::create_dir_all(&bounty_dir).unwrap();
        let bounty_path = bounty_dir.join("342.yml");

        (repo_dir, bounty_path)
    }

    fn cleanup_test_repo(repo_dir: PathBuf) {
        let _ = fs::remove_dir_all(repo_dir);
    }

    #[test]
    fn test_local_verify_success() {
        let (repo_dir, bounty_path) = setup_test_repo("success");
        let yaml = r#"
version: "0.1"
bounty:
  id: "342"
  issue_ref: "github:org/repo#342"
  title: "Success task"
  amount: "10.00"
  currency: "USD"
  difficulty: "easy"
  tags: ["test"]
claim_policy:
  max_total_attempts: 1
  max_concurrent_claims: 1
  cooling_period_hours: 0
  dispute_window_hours: 0
agent_policy:
  allow_autonomous: false
  require_attestation: false
acceptance_criteria:
  tests:
    - name: "echo test"
      command: "echo test_pass_success"
      timeout_seconds: 5
verification:
  sandbox:
    network: "none"
    read_only_root: true
    cpu_limit: "2"
    memory_limit: "4g"
payout:
  trigger: "merge"
"#;
        fs::write(&bounty_path, yaml).unwrap();

        let result = verify_local(&bounty_path, "HEAD").unwrap();
        assert_eq!(result.verdict, VerificationVerdict::Pass);
        assert_eq!(result.checks.len(), 2); // echo test + diff_limit
        assert_eq!(result.checks[0].status, CheckStatus::Pass);

        // Check artifacts
        let guild_dir = repo_dir.join(".guild");
        assert!(guild_dir.join("verification-result.json").exists());
        let test_log = fs::read_to_string(guild_dir.join("artifacts").join("test.log")).unwrap();
        assert!(test_log.contains("test_pass_success"));

        cleanup_test_repo(repo_dir);
    }

    #[test]
    fn test_local_verify_failure() {
        let (repo_dir, bounty_path) = setup_test_repo("fail");
        let yaml = r#"
version: "0.1"
bounty:
  id: "342"
  issue_ref: "github:org/repo#342"
  title: "Failure task"
  amount: "10.00"
  currency: "USD"
  difficulty: "easy"
  tags: ["test"]
claim_policy:
  max_total_attempts: 1
  max_concurrent_claims: 1
  cooling_period_hours: 0
  dispute_window_hours: 0
agent_policy:
  allow_autonomous: false
  require_attestation: false
acceptance_criteria:
  tests:
    - name: "failing command"
      command: "exit 42"
      timeout_seconds: 5
verification:
  sandbox:
    network: "none"
    read_only_root: true
    cpu_limit: "2"
    memory_limit: "4g"
payout:
  trigger: "merge"
"#;
        fs::write(&bounty_path, yaml).unwrap();

        let result = verify_local(&bounty_path, "HEAD").unwrap();
        assert_eq!(result.verdict, VerificationVerdict::Fail);
        assert_eq!(result.checks[0].status, CheckStatus::Fail);

        cleanup_test_repo(repo_dir);
    }

    #[test]
    fn test_local_verify_timeout() {
        let (repo_dir, bounty_path) = setup_test_repo("timeout");
        let yaml = r#"
version: "0.1"
bounty:
  id: "342"
  issue_ref: "github:org/repo#342"
  title: "Timeout task"
  amount: "10.00"
  currency: "USD"
  difficulty: "easy"
  tags: ["test"]
claim_policy:
  max_total_attempts: 1
  max_concurrent_claims: 1
  cooling_period_hours: 0
  dispute_window_hours: 0
agent_policy:
  allow_autonomous: false
  require_attestation: false
acceptance_criteria:
  tests:
    - name: "sleep command"
      command: "sleep 10"
      timeout_seconds: 1
verification:
  sandbox:
    network: "none"
    read_only_root: true
    cpu_limit: "2"
    memory_limit: "4g"
payout:
  trigger: "merge"
"#;
        fs::write(&bounty_path, yaml).unwrap();

        let result = verify_local(&bounty_path, "HEAD").unwrap();
        assert_eq!(result.verdict, VerificationVerdict::Fail);
        assert_eq!(result.checks[0].status, CheckStatus::Fail);
        assert!(result.checks[0]
            .error
            .as_ref()
            .unwrap()
            .contains("timed out"));

        cleanup_test_repo(repo_dir);
    }

    #[test]
    fn test_local_verify_diff_limit() {
        let (repo_dir, bounty_path) = setup_test_repo("diff_limit");

        // Add a commit so we have a base_ref "HEAD~1" to diff against
        fs::write(repo_dir.join("file1.txt"), "hello").unwrap();
        Command::new("git")
            .arg("add")
            .arg("file1.txt")
            .current_dir(&repo_dir)
            .output()
            .unwrap();
        Command::new("git")
            .arg("commit")
            .arg("-m")
            .arg("Commit 1")
            .current_dir(&repo_dir)
            .output()
            .unwrap();

        let yaml = r#"
version: "0.1"
bounty:
  id: "342"
  issue_ref: "github:org/repo#342"
  title: "Diff limit task"
  amount: "10.00"
  currency: "USD"
  difficulty: "easy"
  tags: ["test"]
claim_policy:
  max_total_attempts: 1
  max_concurrent_claims: 1
  cooling_period_hours: 0
  dispute_window_hours: 0
agent_policy:
  allow_autonomous: false
  require_attestation: false
acceptance_criteria:
  tests:
    - name: "echo test"
      command: "echo ok"
      timeout_seconds: 5
  diff_limit:
    max_files: 1
    max_lines_added: 5
verification:
  sandbox:
    network: "none"
    read_only_root: true
    cpu_limit: "2"
    memory_limit: "4g"
payout:
  trigger: "merge"
"#;
        fs::write(&bounty_path, yaml).unwrap();

        // Under limit: write file2.txt with 2 lines, change 1 file.
        fs::write(repo_dir.join("file2.txt"), "line1\nline2\n").unwrap();
        Command::new("git")
            .arg("add")
            .arg("file2.txt")
            .current_dir(&repo_dir)
            .output()
            .unwrap();

        let result = verify_local(&bounty_path, "HEAD").unwrap();
        assert_eq!(result.verdict, VerificationVerdict::Pass);

        // Over limit: write file3.txt as well (making it 2 files changed, max_files is 1)
        fs::write(repo_dir.join("file3.txt"), "line1\n").unwrap();
        Command::new("git")
            .arg("add")
            .arg("file3.txt")
            .current_dir(&repo_dir)
            .output()
            .unwrap();

        let result2 = verify_local(&bounty_path, "HEAD").unwrap();
        assert_eq!(result2.verdict, VerificationVerdict::Fail);
        assert!(result2
            .checks
            .iter()
            .any(|c| c.r#type == "diff_limit" && c.status == CheckStatus::Fail));

        cleanup_test_repo(repo_dir);
    }

    #[test]
    fn test_sandbox_security_enforcement() {
        let doc = run_doctor();
        if !doc.daemon_running {
            println!("Skipping sandbox security test because container daemon is not running.");
            return;
        }

        let (repo_dir, bounty_path) = setup_test_repo("sec");

        let yaml = r#"
version: "0.1"
bounty:
  id: "342"
  issue_ref: "github:org/repo#342"
  title: "Security test"
  amount: "10.00"
  currency: "USD"
  difficulty: "easy"
  tags: ["test"]
claim_policy:
  max_total_attempts: 1
  max_concurrent_claims: 1
  cooling_period_hours: 0
  dispute_window_hours: 0
agent_policy:
  allow_autonomous: false
  require_attestation: false
acceptance_criteria:
  tests:
    - name: "non-root check"
      command: "test \"$(id -u)\" != \"0\""
      timeout_seconds: 5
    - name: "network none check"
      command: "ping -c 1 8.8.8.8 && exit 1 || exit 0"
      timeout_seconds: 5
    - name: "no docker sock check"
      command: "test ! -e /var/run/docker.sock"
      timeout_seconds: 5
verification:
  sandbox:
    image: "alpine:latest"
    network: "none"
    read_only_root: true
    cpu_limit: "2"
    memory_limit: "4g"
payout:
  trigger: "merge"
"#;
        fs::write(&bounty_path, yaml).unwrap();

        let result = verify_sandbox(&bounty_path, "HEAD", None).unwrap();
        assert_eq!(result.verdict, VerificationVerdict::Pass);
        assert_eq!(result.environment.network, "none");
        assert_ne!(result.environment.user, "0:0");

        cleanup_test_repo(repo_dir);
    }

    #[test]
    fn test_cli_pr_dry_run() {
        let (repo_dir, bounty_path) = setup_test_repo("cli_pr");
        let yaml = r#"
version: "0.1"
bounty:
  id: "342"
  issue_ref: "github:org/repo#342"
  title: "Success task"
  amount: "10.00"
  currency: "USD"
  difficulty: "easy"
  tags: ["test"]
claim_policy:
  max_total_attempts: 1
  max_concurrent_claims: 1
  cooling_period_hours: 0
  dispute_window_hours: 0
agent_policy:
  allow_autonomous: false
  require_attestation: false
acceptance_criteria:
  tests:
    - name: "echo test"
      command: "echo test_pass_success"
      timeout_seconds: 5
verification:
  sandbox:
    network: "none"
    read_only_root: true
    cpu_limit: "2"
    memory_limit: "4g"
payout:
  trigger: "merge"
"#;
        fs::write(&bounty_path, yaml).unwrap();

        // 1. Run verify --local
        let ver_res = verify_local(&bounty_path, "HEAD").unwrap();
        assert_eq!(ver_res.verdict, VerificationVerdict::Pass);

        // Locate binary
        let mut bin_path = std::env::current_exe().unwrap();
        // The path points to target/debug/deps/guild_sandbox-...
        // We want target/debug/guild
        bin_path.pop(); // deps
        bin_path.pop(); // debug
        let guild_bin = bin_path.join("guild");

        if !guild_bin.exists() {
            println!("Skipping CLI E2E test because binary is not built yet.");
            cleanup_test_repo(repo_dir);
            return;
        }

        let guild_dir = repo_dir.join(".guild");
        let ver_json_path = guild_dir.join("verification-result.json");
        let key_path = guild_dir.join("keys").join("operator.ed25519");
        let attest_path = guild_dir.join("attest.json");

        // 2. Keygen
        let out = Command::new(&guild_bin)
            .arg("attest")
            .arg("keygen")
            .arg("--out")
            .arg(&key_path)
            .output()
            .unwrap();
        if !out.status.success() {
            panic!(
                "keygen command failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }

        // 3. Attest create
        let out = Command::new(&guild_bin)
            .arg("attest")
            .arg("create")
            .arg("--bounty")
            .arg(&bounty_path)
            .arg("--verification")
            .arg(&ver_json_path)
            .arg("--base")
            .arg("HEAD")
            .arg("--out")
            .arg(&attest_path)
            .arg("--key")
            .arg(&key_path)
            .output()
            .unwrap();
        if !out.status.success() {
            panic!(
                "attest create command failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }

        // 4. PR dry-run
        let out = Command::new(&guild_bin)
            .arg("pr")
            .arg("--bounty")
            .arg(&bounty_path)
            .arg("--attestation")
            .arg(&attest_path)
            .arg("--verification")
            .arg(&ver_json_path)
            .output()
            .unwrap();
        if !out.status.success() {
            panic!(
                "pr command failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }

        let stdout_str = String::from_utf8_lossy(&out.stdout);
        assert!(stdout_str.contains("Bounty Claim: Success task"));
        assert!(stdout_str.contains("Closes #342"));
        assert!(stdout_str.contains("Bounty ID: `342`"));
        assert!(stdout_str.contains("Mode: `local`"));
        assert!(stdout_str.contains("This placeholder was generated by `guild verify --local`."));
        assert!(stdout_str.contains("<!-- guild:attest:v1"));

        cleanup_test_repo(repo_dir);
    }
}
