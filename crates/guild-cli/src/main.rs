use clap::{Parser, Subcommand};
use guild_spec::BountySpec;
use std::fs;
use std::path::PathBuf;
use std::process;

#[derive(Parser)]
#[command(name = "guild")]
#[command(about = "AI Adventurer Guild CLI", long_about = None)]
struct Cli {
    #[arg(long, global = true, default_value = "text")]
    format: String,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Bounty related operations
    Bounty {
        #[command(subcommand)]
        action: BountyCommands,
    },
    /// Run verification checks
    Verify {
        #[arg(long)]
        local: bool,
        #[arg(long)]
        sandbox: bool,
        #[arg(long)]
        bounty: PathBuf,
        #[arg(long, default_value = "main")]
        base: String,
        #[arg(long)]
        sandbox_user: Option<String>,
        #[arg(long)]
        quest: Option<String>,
    },
    /// Attestation related operations
    Attest {
        #[command(subcommand)]
        action: AttestCommands,
    },
    /// Generate PR branch name, title, and body (dry-run only)
    Pr {
        #[arg(long)]
        bounty: PathBuf,
        #[arg(long)]
        attestation: PathBuf,
        #[arg(long)]
        verification: Option<PathBuf>,
        #[arg(long)]
        out_title: Option<PathBuf>,
        #[arg(long)]
        out_body: Option<PathBuf>,
        #[arg(long, default_value_t = true)]
        dry_run: bool,
        #[arg(long)]
        quest: Option<String>,
    },
    /// Claim a bounty to start a quest
    Claim {
        #[arg(long)]
        bounty: PathBuf,
    },
    /// Get the status of a quest
    Status {
        #[arg(long)]
        quest: String,
    },
    /// Abandon a quest
    Abandon {
        #[arg(long)]
        quest: String,
    },
    /// View the event log for a quest
    Watch {
        #[arg(long)]
        quest: String,
    },
    /// Registry related operations
    Registry {
        #[command(subcommand)]
        action: RegistryCommands,
    },
    /// Check system readiness for AI Adventurer Guild
    Doctor,
}

#[derive(Subcommand)]
enum BountyCommands {
    /// Validate a BOUNTY.yml file
    Validate { path: PathBuf },
    /// Canonicalize a BOUNTY.yml file into normalized JSON
    Normalize { path: PathBuf },
    /// Compute the spec hash of a BOUNTY.yml file
    Hash { path: PathBuf },
    /// Print the BOUNTY.yml JSON schema
    Schema,
}

#[derive(Subcommand)]
enum AttestCommands {
    /// Generate a new operator keypair
    Keygen {
        #[arg(long)]
        out: PathBuf,
    },
    /// Create a signed attestation for a quest
    Create {
        #[arg(long)]
        bounty: PathBuf,
        #[arg(long)]
        verification: PathBuf,
        #[arg(long, default_value = "main")]
        base: String,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        quest: Option<String>,
        #[arg(long)]
        key: Option<PathBuf>,
    },
    /// Verify a signed attestation
    Verify {
        path: PathBuf,
        #[arg(long)]
        key: Option<PathBuf>,
        #[arg(long)]
        verification: Option<PathBuf>,
        #[arg(long)]
        bounty: Option<PathBuf>,
    },
    /// Print PR comment block for an attestation
    PrintPrBlock { path: PathBuf },
}

#[derive(Subcommand)]
enum RegistryCommands {
    /// Upload an attestation to a hosted registry
    UploadAttestation {
        #[arg(long)]
        attestation: PathBuf,
        #[arg(long)]
        registry: String,
    },
}

fn load_private_key(
    key_path: Option<PathBuf>,
    repo_dir: &std::path::Path,
) -> Result<ed25519_dalek::SigningKey, String> {
    let path = match key_path {
        Some(p) => p,
        None => repo_dir
            .join(".guild")
            .join("keys")
            .join("operator.ed25519"),
    };

    if path.exists() {
        guild_attest::check_key_permissions(&path);
        let bytes = fs::read(&path).map_err(|e| format!("Failed to read private key: {}", e))?;
        let array: [u8; 32] = bytes
            .try_into()
            .map_err(|_| "Private key must be exactly 32 bytes".to_string())?;
        Ok(ed25519_dalek::SigningKey::from_bytes(&array))
    } else {
        Err(format!(
            "Private key file {:?} does not exist. Run 'guild attest keygen' first.",
            path
        ))
    }
}

fn load_public_key(
    key_path: Option<PathBuf>,
    repo_dir: &std::path::Path,
) -> Result<Option<ed25519_dalek::VerifyingKey>, String> {
    let path = match key_path {
        Some(p) => p,
        None => {
            let default_path = repo_dir.join(".guild").join("keys").join("operator.pub");
            if default_path.exists() {
                default_path
            } else {
                return Ok(None);
            }
        }
    };

    let bytes = fs::read(&path).map_err(|e| format!("Failed to read public key: {}", e))?;
    let array: [u8; 32] = bytes
        .try_into()
        .map_err(|_| "Public key must be exactly 32 bytes".to_string())?;
    let key = ed25519_dalek::VerifyingKey::from_bytes(&array)
        .map_err(|e| format!("Invalid public key: {}", e))?;
    Ok(Some(key))
}

fn main() {
    let cli = Cli::parse();
    let is_json = cli.format == "json";

    match cli.command {
        Commands::Bounty { action } => match action {
            BountyCommands::Validate { path } => {
                let content = match fs::read_to_string(&path) {
                    Ok(c) => c,
                    Err(e) => {
                        print_error(&format!("Failed to read file: {}", e), is_json);
                        process::exit(3);
                    }
                };

                let spec = match BountySpec::parse_yaml(&content) {
                    Ok(s) => s,
                    Err(e) => {
                        print_error(&format!("YAML parsing failed: {}", e), is_json);
                        process::exit(2);
                    }
                };

                match spec.validate() {
                    Ok(_) => {
                        let warnings = spec.validation_warnings();
                        if is_json {
                            let response = serde_json::json!({
                                "valid": true,
                                "warnings": warnings,
                            });
                            println!("{}", serde_json::to_string_pretty(&response).unwrap());
                        } else {
                            println!("Bounty specification is valid.");
                            for warning in warnings {
                                println!("Warning: {}", warning);
                            }
                        }
                    }
                    Err(e) => {
                        print_error(&format!("Validation failed: {}", e), is_json);
                        process::exit(2);
                    }
                }
            }
            BountyCommands::Normalize { path } => {
                let content = match fs::read_to_string(&path) {
                    Ok(c) => c,
                    Err(e) => {
                        print_error(&format!("Failed to read file: {}", e), is_json);
                        process::exit(3);
                    }
                };

                let spec = match BountySpec::parse_yaml(&content) {
                    Ok(s) => s,
                    Err(e) => {
                        print_error(&format!("YAML parsing failed: {}", e), is_json);
                        process::exit(2);
                    }
                };

                if let Err(e) = spec.validate() {
                    print_error(&format!("Validation failed: {}", e), is_json);
                    process::exit(2);
                }

                match spec.canonicalize() {
                    Ok(canonical) => {
                        println!("{}", canonical);
                    }
                    Err(e) => {
                        print_error(&format!("Normalization failed: {}", e), is_json);
                        process::exit(3);
                    }
                }
            }
            BountyCommands::Hash { path } => {
                let content = match fs::read_to_string(&path) {
                    Ok(c) => c,
                    Err(e) => {
                        print_error(&format!("Failed to read file: {}", e), is_json);
                        process::exit(3);
                    }
                };

                let spec = match BountySpec::parse_yaml(&content) {
                    Ok(s) => s,
                    Err(e) => {
                        print_error(&format!("YAML parsing failed: {}", e), is_json);
                        process::exit(2);
                    }
                };

                if let Err(e) = spec.validate() {
                    print_error(&format!("Validation failed: {}", e), is_json);
                    process::exit(2);
                }

                match spec.compute_spec_hash() {
                    Ok(hash) => {
                        if is_json {
                            println!(r#"{{"hash":"{}"}}"#, hash);
                        } else {
                            println!("{}", hash);
                        }
                    }
                    Err(e) => {
                        print_error(&format!("Hash computation failed: {}", e), is_json);
                        process::exit(3);
                    }
                }
            }
            BountyCommands::Schema => {
                println!("{}", BountySpec::get_schema());
            }
        },
        Commands::Verify {
            local,
            sandbox,
            bounty,
            base,
            sandbox_user,
            quest,
        } => {
            if local && sandbox {
                print_error(
                    "Cannot specify both --local and --sandbox verification",
                    is_json,
                );
                process::exit(3);
            }
            if !local && !sandbox {
                print_error(
                    "Must specify either --local or --sandbox verification",
                    is_json,
                );
                process::exit(3);
            }

            let parent = bounty.parent().unwrap_or_else(|| std::path::Path::new("."));
            let repo_dir = match guild_git::repo_root(parent) {
                Ok(r) => r,
                Err(e) => {
                    print_error(&format!("Failed to locate repo root: {}", e), is_json);
                    process::exit(3);
                }
            };

            if let Some(ref q_id) = quest {
                let record = match guild_registry::get_quest(&repo_dir, q_id) {
                    Ok(r) => r,
                    Err(e) => {
                        print_error(&format!("Quest error: {}", e), is_json);
                        process::exit(3);
                    }
                };
                if record.state != guild_core::QuestState::Claimed {
                    print_error(
                        &format!(
                            "Invalid state transition: quest is in state {:?}",
                            record.state
                        ),
                        is_json,
                    );
                    process::exit(3);
                }
                // Check bounty ID matches
                let content = match fs::read_to_string(&bounty) {
                    Ok(c) => c,
                    Err(e) => {
                        print_error(&format!("Failed to read bounty file: {}", e), is_json);
                        process::exit(3);
                    }
                };
                let spec = match BountySpec::parse_yaml(&content) {
                    Ok(s) => s,
                    Err(e) => {
                        print_error(&format!("Bounty spec parsing failed: {}", e), is_json);
                        process::exit(2);
                    }
                };
                if record.bounty_id != spec.bounty.id {
                    print_error(
                        &format!(
                            "Quest bounty ID mismatch: quest has '{}', but spec has '{}'",
                            record.bounty_id, spec.bounty.id
                        ),
                        is_json,
                    );
                    process::exit(3);
                }
            }

            let result = if local {
                guild_sandbox::verify_local(&bounty, &base)
            } else {
                guild_sandbox::verify_sandbox(&bounty, &base, sandbox_user.as_deref())
            };

            match result {
                Ok(res) => {
                    if is_json {
                        println!("{}", serde_json::to_string_pretty(&res).unwrap());
                    } else {
                        println!("Verification Verdict: {:?}", res.verdict);
                        for check in &res.checks {
                            println!(
                                "Check [{}]: {:?} ({} ms)",
                                check.r#type, check.status, check.duration_ms
                            );
                            if let Some(ref err) = check.error {
                                println!("  Error: {}", err);
                            }
                        }
                    }

                    match res.verdict {
                        guild_core::VerificationVerdict::Pass => {
                            if let Some(ref q_id) = quest {
                                if let Err(e) = guild_registry::transition_quest_state(
                                    &repo_dir,
                                    q_id,
                                    guild_core::QuestState::Verified,
                                    Some(format!("{:?}", res.verdict)),
                                    None,
                                    Some(".guild/verification-result.json".to_string()),
                                    None,
                                    None,
                                    None,
                                ) {
                                    print_error(
                                        &format!("Failed to transition quest state: {}", e),
                                        is_json,
                                    );
                                    process::exit(3);
                                }
                            }
                            process::exit(0)
                        }
                        _ => process::exit(1),
                    }
                }
                Err(e) => {
                    if e.contains("Validation failed")
                        || e.contains("parsing failed")
                        || e.contains("Invalid")
                    {
                        print_error(&e, is_json);
                        process::exit(2);
                    } else {
                        print_error(&e, is_json);
                        process::exit(3);
                    }
                }
            }
        }
        Commands::Attest { action } => match action {
            AttestCommands::Keygen { out } => {
                let signing_key = guild_attest::generate_keypair();
                let verifying_key = signing_key.verifying_key();

                if let Some(parent) = out.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                if let Err(e) = fs::write(&out, signing_key.to_bytes()) {
                    print_error(&format!("Failed to write private key: {}", e), is_json);
                    process::exit(3);
                }

                let pub_out = out.with_extension("pub");
                if let Err(e) = fs::write(&pub_out, verifying_key.to_bytes()) {
                    print_error(&format!("Failed to write public key: {}", e), is_json);
                    process::exit(3);
                }

                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(&out, fs::Permissions::from_mode(0o600));
                }

                if is_json {
                    println!(r#"{{"generated":true}}"#);
                } else {
                    println!("Operator keypair generated successfully.");
                    println!("Private key: {:?}", out);
                    println!("Public key: {:?}", pub_out);
                }
            }
            AttestCommands::Create {
                bounty,
                verification,
                base,
                out,
                quest,
                key,
            } => {
                let parent = bounty.parent().unwrap_or_else(|| std::path::Path::new("."));
                let repo_dir = match guild_git::repo_root(parent) {
                    Ok(r) => r,
                    Err(e) => {
                        print_error(&format!("Failed to locate repo root: {}", e), is_json);
                        process::exit(3);
                    }
                };

                let signing_key = match load_private_key(key, &repo_dir) {
                    Ok(k) => k,
                    Err(e) => {
                        print_error(&format!("Key loading failed: {}", e), is_json);
                        process::exit(3);
                    }
                };

                if let Some(ref q_id) = quest {
                    let record = match guild_registry::get_quest(&repo_dir, q_id) {
                        Ok(r) => r,
                        Err(e) => {
                            print_error(&format!("Quest error: {}", e), is_json);
                            process::exit(3);
                        }
                    };
                    if record.state != guild_core::QuestState::Verified {
                        print_error(
                            &format!(
                                "Invalid state transition: quest is in state {:?}",
                                record.state
                            ),
                            is_json,
                        );
                        process::exit(3);
                    }
                    // Validate bounty ID matches
                    let content = match fs::read_to_string(&bounty) {
                        Ok(c) => c,
                        Err(e) => {
                            print_error(&format!("Failed to read bounty file: {}", e), is_json);
                            process::exit(3);
                        }
                    };
                    let spec = match BountySpec::parse_yaml(&content) {
                        Ok(s) => s,
                        Err(e) => {
                            print_error(&format!("Bounty spec parsing failed: {}", e), is_json);
                            process::exit(2);
                        }
                    };
                    if record.bounty_id != spec.bounty.id {
                        print_error(
                            &format!(
                                "Quest bounty ID mismatch: quest has '{}', but spec has '{}'",
                                record.bounty_id, spec.bounty.id
                            ),
                            is_json,
                        );
                        process::exit(3);
                    }
                }

                match guild_attest::AttestationBundle::create(
                    &bounty,
                    &verification,
                    quest.as_deref(),
                    &base,
                    &signing_key,
                ) {
                    Ok(bundle) => {
                        if let Some(parent) = out.parent() {
                            let _ = fs::create_dir_all(parent);
                        }
                        let bundle_json = serde_json::to_string_pretty(&bundle).unwrap();
                        if let Err(e) = fs::write(&out, &bundle_json) {
                            print_error(
                                &format!("Failed to write attestation JSON: {}", e),
                                is_json,
                            );
                            process::exit(3);
                        }

                        if let Some(ref q_id) = quest {
                            if let Err(e) = guild_registry::transition_quest_state(
                                &repo_dir,
                                q_id,
                                guild_core::QuestState::Attested,
                                None,
                                Some(bundle.payload.attestation_id.clone()),
                                None,
                                Some(out.to_string_lossy().to_string()),
                                None,
                                None,
                            ) {
                                print_error(
                                    &format!("Failed to transition quest state: {}", e),
                                    is_json,
                                );
                                process::exit(3);
                            }
                        }

                        if is_json {
                            println!("{}", bundle_json);
                        } else {
                            println!("Attestation created and written successfully to {:?}", out);
                            println!("Attestation ID: {}", bundle.payload.attestation_id);
                        }
                    }
                    Err(e) => {
                        print_error(&format!("Failed to create attestation: {}", e), is_json);
                        process::exit(3);
                    }
                }
            }
            AttestCommands::Verify {
                path,
                key,
                verification,
                bounty,
            } => {
                let content = match fs::read_to_string(&path) {
                    Ok(c) => c,
                    Err(e) => {
                        print_error(&format!("Failed to read attestation file: {}", e), is_json);
                        process::exit(3);
                    }
                };

                let bundle: guild_attest::AttestationBundle = match serde_json::from_str(&content) {
                    Ok(b) => b,
                    Err(e) => {
                        print_error(&format!("Failed to parse attestation JSON: {}", e), is_json);
                        process::exit(2);
                    }
                };

                let repo_dir = match guild_git::repo_root(std::path::Path::new(".")) {
                    Ok(r) => r,
                    Err(e) => {
                        print_error(&format!("Failed to locate repo root: {}", e), is_json);
                        process::exit(3);
                    }
                };

                // Verify cryptographic signature
                if let Err(e) = bundle.verify() {
                    print_error(
                        &format!("Cryptographic signature verification failed: {}", e),
                        is_json,
                    );
                    process::exit(1);
                }

                // If key is supplied, verify it matches
                if let Ok(Some(expected_pub_key)) = load_public_key(key, &repo_dir) {
                    let expected_hex = hex::encode(expected_pub_key.to_bytes());
                    if expected_hex != bundle.signature.public_key {
                        print_error("Public key mismatch", is_json);
                        process::exit(1);
                    }
                }

                // If verification result and bounty files are supplied, verify integrity
                if let (Some(ver_path), Some(bty_path)) = (verification, bounty) {
                    if let Err(e) = bundle.verify_integrity(&ver_path, &bty_path, &repo_dir) {
                        print_error(
                            &format!("Attestation integrity verification failed: {}", e),
                            is_json,
                        );
                        process::exit(1);
                    }
                }

                if is_json {
                    println!(r#"{{"verified":true}}"#);
                } else {
                    println!("Attestation signature is valid and verified.");
                }
            }
            AttestCommands::PrintPrBlock { path } => {
                let content = match fs::read_to_string(&path) {
                    Ok(c) => c,
                    Err(e) => {
                        print_error(&format!("Failed to read attestation file: {}", e), is_json);
                        process::exit(3);
                    }
                };

                let bundle: guild_attest::AttestationBundle = match serde_json::from_str(&content) {
                    Ok(b) => b,
                    Err(e) => {
                        print_error(&format!("Failed to parse attestation JSON: {}", e), is_json);
                        process::exit(2);
                    }
                };

                println!("{}", bundle.generate_pr_comment_block());
            }
        },
        Commands::Pr {
            bounty,
            attestation,
            verification,
            out_title,
            out_body,
            dry_run,
            quest,
        } => {
            let bounty_content = match fs::read_to_string(&bounty) {
                Ok(c) => c,
                Err(e) => {
                    print_error(&format!("Failed to read bounty file: {}", e), is_json);
                    process::exit(3);
                }
            };
            let spec = match BountySpec::parse_yaml(&bounty_content) {
                Ok(s) => s,
                Err(e) => {
                    print_error(&format!("Bounty spec parsing failed: {}", e), is_json);
                    process::exit(2);
                }
            };

            let attest_content = match fs::read_to_string(&attestation) {
                Ok(c) => c,
                Err(e) => {
                    print_error(&format!("Failed to read attestation file: {}", e), is_json);
                    process::exit(3);
                }
            };
            let bundle: guild_attest::AttestationBundle =
                match serde_json::from_str(&attest_content) {
                    Ok(b) => b,
                    Err(e) => {
                        print_error(&format!("Failed to parse attestation JSON: {}", e), is_json);
                        process::exit(2);
                    }
                };

            // 1. signature verify & digest check
            if let Err(e) = bundle.verify() {
                print_error(
                    &format!("Cryptographic signature verification failed: {}", e),
                    is_json,
                );
                process::exit(1);
            }

            // recompute digest
            let digest = bundle.compute_digest();
            if digest.is_empty() {
                print_error("Failed to recompute attestation digest", is_json);
                process::exit(1);
            }

            // 2. Resolve verification result and verify integrity
            let ver_res_path = match verification {
                Some(p) => p,
                None => attestation
                    .parent()
                    .unwrap_or_else(|| std::path::Path::new("."))
                    .join("verification-result.json"),
            };

            let parent = bounty.parent().unwrap_or_else(|| std::path::Path::new("."));
            let repo_dir = match guild_git::repo_root(parent) {
                Ok(r) => r,
                Err(e) => {
                    print_error(&format!("Failed to locate repo root: {}", e), is_json);
                    process::exit(3);
                }
            };

            if let Some(ref q_id) = quest {
                let record = match guild_registry::get_quest(&repo_dir, q_id) {
                    Ok(r) => r,
                    Err(e) => {
                        print_error(&format!("Quest error: {}", e), is_json);
                        process::exit(3);
                    }
                };
                if record.state != guild_core::QuestState::Attested {
                    print_error(
                        &format!(
                            "Invalid state transition: quest is in state {:?}",
                            record.state
                        ),
                        is_json,
                    );
                    process::exit(3);
                }
                if record.bounty_id != spec.bounty.id {
                    print_error(
                        &format!(
                            "Quest bounty ID mismatch: quest has '{}', but spec has '{}'",
                            record.bounty_id, spec.bounty.id
                        ),
                        is_json,
                    );
                    process::exit(3);
                }
            }

            if let Err(e) = bundle.verify_integrity(&ver_res_path, &bounty, &repo_dir) {
                print_error(&format!("Integrity verification failed: {}", e), is_json);
                process::exit(1);
            }

            // Check verdict is pass
            let ver_res_content = match fs::read_to_string(&ver_res_path) {
                Ok(c) => c,
                Err(e) => {
                    print_error(
                        &format!("Failed to read verification result file: {}", e),
                        is_json,
                    );
                    process::exit(3);
                }
            };
            let ver_res: guild_core::VerificationResult =
                match serde_json::from_str(&ver_res_content) {
                    Ok(v) => v,
                    Err(e) => {
                        print_error(
                            &format!("Failed to parse verification result JSON: {}", e),
                            is_json,
                        );
                        process::exit(2);
                    }
                };
            if ver_res.verdict != guild_core::VerificationVerdict::Pass {
                print_error(
                    "cannot create PR body from non-passing verification result",
                    is_json,
                );
                process::exit(1);
            }

            // Extract env metrics
            let mode = &ver_res.verification_mode;
            let runner = &ver_res.environment.runner;
            let image = ver_res.environment.image.as_deref().unwrap_or("none");
            let network = &ver_res.environment.network;
            let user = &ver_res.environment.user;
            let read_only = ver_res.environment.read_only_root;

            // 3. PR title: [Bounty <bounty_id>] <title>
            let pr_title = format!("[Bounty {}] {}", spec.bounty.id, spec.bounty.title);

            // 4. PR branch: guild/<bounty_id>-<short_att_id>
            let short_att_id = if bundle.payload.attestation_id.starts_with("att_") {
                &bundle.payload.attestation_id
                    [4..std::cmp::min(12, bundle.payload.attestation_id.len())]
            } else {
                &bundle.payload.attestation_id
                    [0..std::cmp::min(8, bundle.payload.attestation_id.len())]
            };
            let pr_branch = format!(
                "guild/{}-{}",
                guild_spec::sanitize_branch_name(&spec.bounty.id),
                short_att_id
            );

            // 5. Closes #<issue_number>
            let issue_number = spec.bounty.issue_ref.split('#').next_back().unwrap_or("");

            let att_dir = attestation
                .parent()
                .unwrap_or_else(|| std::path::Path::new("."));
            let risk_note_path = att_dir.join("artifacts").join("risk.md");
            let risk_note = if risk_note_path.exists() {
                fs::read_to_string(&risk_note_path)
                    .unwrap_or_else(|_| "Failed to read risk note.".to_string())
            } else {
                let fallback = att_dir.join("risk.md");
                if fallback.exists() {
                    fs::read_to_string(&fallback)
                        .unwrap_or_else(|_| "Failed to read risk note.".to_string())
                } else {
                    "No risk note was found.".to_string()
                }
            };

            // Replace mode placeholder dynamically
            let dynamic_risk_note = risk_note
                .replace(
                    "This placeholder was generated by guild verify --local.",
                    &format!(
                        "This placeholder was generated by `guild verify --{}`.",
                        mode
                    ),
                )
                .replace(
                    "This placeholder was generated by guild verify --sandbox.",
                    &format!(
                        "This placeholder was generated by `guild verify --{}`.",
                        mode
                    ),
                );

            let pr_body = format!(
                "# Bounty Claim: {}\n\n\
                 Closes #{}\n\n\
                 ## Bounty\n\n\
                 - Bounty ID: `{}`\n\
                 - Issue Ref: `{}`\n\
                 - Spec Hash: `{}`\n\
                 - Global Bounty ID: `{}`\n\n\
                 ## AI Assistance Disclosure\n\n\
                 This pull request was prepared with AI assistance. The operator is responsible for the submitted changes.\n\n\
                 ## Verification Summary\n\n\
                 - Verdict: **PASS**\n\
                 - Mode: `{}`\n\
                 - Runner: `{}`\n\
                 - Image: `{}`\n\
                 - Network: `{}`\n\
                 - User: `{}`\n\
                 - Read-only root: `{}`\n\n\
                 ## Risk Note\n\n\
                 {}\n\n\
                 ## Guild Attestation\n\n\
                 {}\n",
                spec.bounty.title,
                issue_number,
                spec.bounty.id,
                spec.bounty.issue_ref,
                spec.compute_spec_hash().unwrap_or_default(),
                bundle.payload.bounty_global_id,
                mode,
                runner,
                image,
                network,
                user,
                read_only,
                dynamic_risk_note.trim(),
                bundle.generate_pr_comment_block()
            );

            let title_path_str = out_title.as_ref().map(|p| p.to_string_lossy().to_string());
            let body_path_str = out_body.as_ref().map(|p| p.to_string_lossy().to_string());

            if let Some(ref q_id) = quest {
                if let Err(e) = guild_registry::transition_quest_state(
                    &repo_dir,
                    q_id,
                    guild_core::QuestState::PrDryRun,
                    None,
                    None,
                    None,
                    None,
                    title_path_str,
                    body_path_str,
                ) {
                    print_error(&format!("Failed to transition quest state: {}", e), is_json);
                    process::exit(3);
                }
            }

            eprintln!("PR dry-run completed successfully.");
            eprintln!("Branch to create: {}", pr_branch);

            if let Some(t_path) = out_title {
                if let Err(e) = fs::write(&t_path, &pr_title) {
                    print_error(&format!("Failed to write PR title: {}", e), is_json);
                    process::exit(3);
                }
                eprintln!("PR title written to {:?}", t_path);
            } else if !is_json {
                println!("--- PR TITLE ---");
                println!("{}", pr_title);
            }

            if let Some(b_path) = out_body {
                if let Err(e) = fs::write(&b_path, &pr_body) {
                    print_error(&format!("Failed to write PR body: {}", e), is_json);
                    process::exit(3);
                }
                eprintln!("PR body written to {:?}", b_path);
            } else if !is_json {
                println!("--- PR BODY ---");
                println!("{}", pr_body);
            }

            if is_json {
                let res_json = serde_json::json!({
                    "branch": pr_branch,
                    "title": pr_title,
                    "body": pr_body,
                    "dry_run": dry_run
                });
                println!("{}", serde_json::to_string_pretty(&res_json).unwrap());
            }
        }
        Commands::Claim { bounty } => match guild_registry::claim_quest(&bounty) {
            Ok(record) => {
                if is_json {
                    println!("{}", serde_json::to_string_pretty(&record).unwrap());
                } else {
                    println!("Quest claimed successfully.");
                    println!("Quest ID: {}", record.quest_id);
                    println!("Bounty Global ID: {}", record.bounty_global_id);
                    println!("State: {:?}", record.state);
                }
            }
            Err(e) => {
                print_error(&e, is_json);
                process::exit(3);
            }
        },
        Commands::Status { quest } => {
            let repo_dir = match guild_git::repo_root(std::path::Path::new(".")) {
                Ok(r) => r,
                Err(e) => {
                    print_error(&format!("Failed to locate repo root: {}", e), is_json);
                    process::exit(3);
                }
            };
            match guild_registry::get_quest(&repo_dir, &quest) {
                Ok(record) => {
                    if is_json {
                        println!("{}", serde_json::to_string_pretty(&record).unwrap());
                    } else {
                        println!("Quest ID: {}", record.quest_id);
                        println!("Bounty ID: {}", record.bounty_id);
                        println!("State: {:?}", record.state);
                        println!("Claimed At: {}", record.claimed_at);
                        println!("Expires At: {}", record.expires_at);
                    }
                }
                Err(e) => {
                    print_error(&e, is_json);
                    process::exit(3);
                }
            }
        }
        Commands::Abandon { quest } => {
            let repo_dir = match guild_git::repo_root(std::path::Path::new(".")) {
                Ok(r) => r,
                Err(e) => {
                    print_error(&format!("Failed to locate repo root: {}", e), is_json);
                    process::exit(3);
                }
            };
            match guild_registry::transition_quest_state(
                &repo_dir,
                &quest,
                guild_core::QuestState::Abandoned,
                None,
                None,
                None,
                None,
                None,
                None,
            ) {
                Ok(_) => {
                    if is_json {
                        println!(r#"{{"quest_id":"{}","state":"abandoned"}}"#, quest);
                    } else {
                        println!("Quest '{}' has been abandoned.", quest);
                    }
                }
                Err(e) => {
                    print_error(&e, is_json);
                    process::exit(3);
                }
            }
        }
        Commands::Watch { quest } => {
            let repo_dir = match guild_git::repo_root(std::path::Path::new(".")) {
                Ok(r) => r,
                Err(e) => {
                    print_error(&format!("Failed to locate repo root: {}", e), is_json);
                    process::exit(3);
                }
            };
            match guild_registry::get_event_log(&repo_dir) {
                Ok(log) => {
                    let mut matching_events = Vec::new();
                    for line in log.lines() {
                        if let Ok(event) = serde_json::from_str::<serde_json::Value>(line) {
                            if event.get("quest_id").and_then(|v| v.as_str()) == Some(&quest) {
                                matching_events.push(event);
                            }
                        }
                    }
                    matching_events.sort_by(|a, b| {
                        let a_at = a.get("at").and_then(|v| v.as_str()).unwrap_or("");
                        let b_at = b.get("at").and_then(|v| v.as_str()).unwrap_or("");
                        a_at.cmp(b_at)
                    });
                    if is_json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&matching_events).unwrap()
                        );
                    } else {
                        println!("Event Log for Quest '{}':", quest);
                        for ev in matching_events {
                            let r_type =
                                ev.get("type").and_then(|v| v.as_str()).unwrap_or("unknown");
                            let at = ev.get("at").and_then(|v| v.as_str()).unwrap_or("unknown");
                            println!("  [{}] {} at {}", quest, r_type, at);
                        }
                    }
                }
                Err(e) => {
                    print_error(&e, is_json);
                    process::exit(3);
                }
            }
        }
        Commands::Registry { action } => match action {
            RegistryCommands::UploadAttestation {
                attestation,
                registry,
            } => {
                let content = match fs::read_to_string(&attestation) {
                    Ok(c) => c,
                    Err(e) => {
                        print_error(&format!("Failed to read attestation file: {}", e), is_json);
                        process::exit(3);
                    }
                };

                let bundle: serde_json::Value = match serde_json::from_str(&content) {
                    Ok(b) => b,
                    Err(e) => {
                        print_error(&format!("Failed to parse attestation JSON: {}", e), is_json);
                        process::exit(2);
                    }
                };

                let url = format!("{}/v0/attestations", registry.trim_end_matches('/'));
                let response = ureq::post(&url).send_json(bundle);

                match response {
                    Ok(resp) => {
                        let resp_json: serde_json::Value = match resp.into_json() {
                            Ok(j) => j,
                            Err(e) => {
                                print_error(
                                    &format!("Failed to parse registry response: {}", e),
                                    is_json,
                                );
                                process::exit(3);
                            }
                        };
                        println!("{}", serde_json::to_string_pretty(&resp_json).unwrap());
                        process::exit(0);
                    }
                    Err(ureq::Error::Status(code, resp)) => {
                        let err_text = resp.into_string().unwrap_or_default();
                        print_error(
                            &format!(
                                "Registry server returned error status {}: {}",
                                code, err_text
                            ),
                            is_json,
                        );
                        process::exit(3);
                    }
                    Err(e) => {
                        print_error(
                            &format!("Failed to send request to registry: {}", e),
                            is_json,
                        );
                        process::exit(3);
                    }
                }
            }
        },
        Commands::Doctor => {
            let report = guild_sandbox::run_doctor();
            if is_json {
                println!("{}", serde_json::to_string_pretty(&report).unwrap());
            } else {
                println!("System Readiness Report:");
                println!(
                    "  Git available: {}",
                    if report.git_available { "YES" } else { "NO" }
                );
                println!(
                    "  Docker available: {}",
                    if report.docker_available { "YES" } else { "NO" }
                );
                println!(
                    "  Podman available: {}",
                    if report.podman_available { "YES" } else { "NO" }
                );
                println!(
                    "  Container daemon running: {}",
                    if report.daemon_running { "YES" } else { "NO" }
                );
                println!(
                    "  Hello-world run test: {}",
                    if report.hello_world_ok { "YES" } else { "NO" }
                );
                println!(
                    "  Can write to artifacts: {}",
                    if report.can_write_artifact {
                        "YES"
                    } else {
                        "NO"
                    }
                );
                println!(
                    "  Can write sandbox copy: {}",
                    if report.can_write_workspace_copy {
                        "YES"
                    } else {
                        "NO"
                    }
                );
                if !report.warnings.is_empty() {
                    println!("\nWarnings / Errors:");
                    for warn in &report.warnings {
                        println!("  - {}", warn);
                    }
                }
            }
            if report.git_available
                && (report.docker_available || report.podman_available)
                && report.daemon_running
            {
                process::exit(0);
            } else {
                process::exit(1);
            }
        }
    }
}

fn print_error(msg: &str, is_json: bool) {
    if is_json {
        eprintln!(
            r#"{{"valid":false,"error":"{}"}}"#,
            msg.replace('"', "\\\"")
        );
    } else {
        eprintln!("Error: {}", msg);
    }
}
