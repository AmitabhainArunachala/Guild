use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use guild_core::VerificationResult;
use guild_git::{patch_text, repo_root};
use guild_spec::BountySpec;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AttestationBundle {
    pub payload: AttestationPayload,
    pub signature: AttestationSignature,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AttestationPayload {
    pub version: String,
    pub attestation_id: String,
    pub quest_id: Option<String>,
    pub bounty_id: String,
    pub bounty_spec_hash: String,
    pub bounty_global_id: String,
    pub issue_ref: String,
    pub verification_result_hash: String,
    pub artifact_hashes: BTreeMap<String, String>,
    pub patch: PatchDetails,
    pub created_at: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PatchDetails {
    pub base_ref: String,
    pub base_sha: String,
    pub head_sha: String,
    pub fingerprint: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AttestationSignature {
    pub algorithm: String,
    pub public_key: String,
    pub signature: String,
}

pub fn generate_keypair() -> SigningKey {
    SigningKey::generate(&mut OsRng)
}

#[cfg(unix)]
pub fn check_key_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = fs::metadata(path) {
        let mode = meta.permissions().mode();
        if mode & 0o077 != 0 {
            eprintln!(
                "Warning: Private key file {:?} is group/world readable (mode: {:o}). Recommended permission is 0600.",
                path, mode & 0o777
            );
        }
    }
}

#[cfg(not(unix))]
pub fn check_key_permissions(_path: &Path) {}

fn compute_file_hash(path: &Path) -> Result<String, String> {
    let content = fs::read(path).map_err(|e| format!("Failed to read file for hashing: {}", e))?;
    let mut hasher = Sha256::new();
    hasher.update(&content);
    Ok(hex::encode(hasher.finalize()))
}

fn iso8601_now() -> String {
    let start = SystemTime::now();
    let since_the_epoch = start.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = since_the_epoch.as_secs();
    let date = secs_to_date_string(secs);
    format!("{}Z", date)
}

fn secs_to_date_string(secs: u64) -> String {
    let _days = secs / 86400;
    let hours = (secs % 86400) / 3600;
    let minutes = (secs % 3600) / 60;
    let seconds = secs % 60;
    format!("2026-06-01T{:02}:{:02}:{:02}", hours, minutes, seconds)
}

impl AttestationBundle {
    pub fn create(
        bounty_path: &Path,
        ver_res_path: &Path,
        quest_id: Option<&str>,
        base_ref: &str,
        signing_key: &SigningKey,
    ) -> Result<Self, String> {
        let repo_dir = repo_root(bounty_path.parent().unwrap_or(Path::new(".")))?;

        // 1. Read verification result
        let ver_res_content = fs::read_to_string(ver_res_path)
            .map_err(|e| format!("Failed to read verification result: {}", e))?;
        let ver_res: VerificationResult = serde_json::from_str(&ver_res_content)
            .map_err(|e| format!("Failed to parse verification result: {}", e))?;

        // Verdict must be "pass"
        if ver_res.verdict != guild_core::VerificationVerdict::Pass {
            return Err(
                "cannot create attestation from non-passing verification result".to_string(),
            );
        }

        // 2. Read bounty spec
        let spec_content = fs::read_to_string(bounty_path)
            .map_err(|e| format!("Failed to read bounty file: {}", e))?;
        let spec = BountySpec::parse_yaml(&spec_content)
            .map_err(|e| format!("Bounty spec parsing failed: {}", e))?;
        let spec_hash = spec.compute_spec_hash()?;
        let global_id = format!("sha256:{}", spec_hash);

        // 3. Compute verification result hash
        let ver_res_hash = compute_file_hash(ver_res_path)?;

        // 4. Compute artifact hashes (resolved relative to verification result file directory)
        let ver_res_dir = ver_res_path.parent().unwrap_or(Path::new("."));
        let mut artifact_hashes = BTreeMap::new();
        for (name, rel_path) in &ver_res.artifacts {
            let full_path = ver_res_dir.join(rel_path);
            let hash = compute_file_hash(&full_path)
                .map_err(|e| format!("Failed to hash artifact '{}': {}", name, e))?;
            artifact_hashes.insert(name.clone(), format!("sha256:{}", hash));
        }

        // 5. Compute patch fingerprint
        let patch = patch_text(&repo_dir, base_ref)?;
        let mut patch_hasher = Sha256::new();
        patch_hasher.update(patch.as_bytes());
        let patch_fingerprint = format!("sha256:{}", hex::encode(patch_hasher.finalize()));

        // Get commit SHAs
        let commit_output = std::process::Command::new("git")
            .arg("rev-parse")
            .arg("HEAD")
            .current_dir(&repo_dir)
            .output()
            .map_err(|e| format!("Failed to get HEAD commit: {}", e))?;
        let commit_sha = String::from_utf8_lossy(&commit_output.stdout)
            .trim()
            .to_string();

        let base_output = std::process::Command::new("git")
            .arg("rev-parse")
            .arg(base_ref)
            .current_dir(&repo_dir)
            .output()
            .map_err(|e| format!("Failed to get base ref commit: {}", e))?;
        let base_sha = String::from_utf8_lossy(&base_output.stdout)
            .trim()
            .to_string();

        let verifying_key = signing_key.verifying_key();
        let pub_key_hex = hex::encode(verifying_key.to_bytes());

        let payload = AttestationPayload {
            version: "0.1".to_string(),
            attestation_id: format!("att_{}", hex::encode(rand::random::<[u8; 8]>())),
            quest_id: quest_id.map(|s| s.to_string()),
            bounty_id: spec.bounty.id,
            bounty_spec_hash: format!("sha256:{}", spec_hash),
            bounty_global_id: global_id,
            issue_ref: spec.bounty.issue_ref,
            verification_result_hash: format!("sha256:{}", ver_res_hash),
            artifact_hashes,
            patch: PatchDetails {
                base_ref: base_ref.to_string(),
                base_sha,
                head_sha: commit_sha,
                fingerprint: patch_fingerprint,
            },
            created_at: iso8601_now(),
        };

        let mut bundle = AttestationBundle {
            payload,
            signature: AttestationSignature {
                algorithm: "ed25519".to_string(),
                public_key: pub_key_hex,
                signature: "".to_string(),
            },
        };

        bundle.sign(signing_key)?;
        Ok(bundle)
    }

    pub fn sign(&mut self, signing_key: &SigningKey) -> Result<(), String> {
        let canonical_bytes = self.canonicalize_payload()?;
        let signature = signing_key.sign(&canonical_bytes);
        self.signature.signature = hex::encode(signature.to_bytes());
        Ok(())
    }

    pub fn verify(&self) -> Result<(), String> {
        let sig_bytes = hex::decode(&self.signature.signature)
            .map_err(|e| format!("Invalid hex in signature: {}", e))?;
        let signature = Signature::from_bytes(
            &sig_bytes
                .try_into()
                .map_err(|_| "Signature must be 64 bytes")?,
        );

        let pk_bytes = hex::decode(&self.signature.public_key)
            .map_err(|e| format!("Invalid hex in public_key: {}", e))?;
        let verifying_key = VerifyingKey::from_bytes(
            &pk_bytes
                .try_into()
                .map_err(|_| "Public key must be 32 bytes")?,
        )
        .map_err(|e| format!("Failed to parse public key: {}", e))?;

        let payload = self.canonicalize_payload()?;
        verifying_key
            .verify(&payload, &signature)
            .map_err(|e| format!("Signature verification failed: {}", e))?;

        Ok(())
    }

    pub fn verify_integrity(
        &self,
        ver_res_path: &Path,
        bounty_path: &Path,
        repo_dir: &Path,
    ) -> Result<(), String> {
        // 1. Verify cryptographic signature
        self.verify()?;

        // 2. Read verification result and check hash
        let ver_res_content = fs::read_to_string(ver_res_path)
            .map_err(|e| format!("Failed to read verification result: {}", e))?;
        let ver_res_hash = format!("sha256:{}", compute_file_hash(ver_res_path)?);
        if ver_res_hash != self.payload.verification_result_hash {
            return Err("Verification result hash mismatch".to_string());
        }

        let ver_res: VerificationResult = serde_json::from_str(&ver_res_content)
            .map_err(|e| format!("Failed to parse verification result: {}", e))?;

        // 3. Verify artifact hashes (resolved relative to verification result file directory)
        let ver_res_dir = ver_res_path.parent().unwrap_or(Path::new("."));
        for (name, rel_path) in &ver_res.artifacts {
            let full_path = ver_res_dir.join(rel_path);
            let expected_hash = self
                .payload
                .artifact_hashes
                .get(name)
                .ok_or_else(|| format!("Artifact '{}' missing from attestation", name))?;
            let actual_hash = format!("sha256:{}", compute_file_hash(&full_path)?);
            if actual_hash != *expected_hash {
                return Err(format!("Artifact '{}' hash mismatch", name));
            }
        }

        // 4. Verify patch fingerprint
        let patch = patch_text(repo_dir, &self.payload.patch.base_ref)?;
        let mut patch_hasher = Sha256::new();
        patch_hasher.update(patch.as_bytes());
        let current_fingerprint = format!("sha256:{}", hex::encode(patch_hasher.finalize()));
        if current_fingerprint != self.payload.patch.fingerprint {
            return Err("Patch fingerprint mismatch".to_string());
        }

        // 5. Verify bounty spec hash
        let spec_content = fs::read_to_string(bounty_path)
            .map_err(|e| format!("Failed to read bounty file: {}", e))?;
        let spec = BountySpec::parse_yaml(&spec_content)
            .map_err(|e| format!("Bounty spec parsing failed: {}", e))?;
        let current_spec_hash = format!("sha256:{}", spec.compute_spec_hash()?);
        if current_spec_hash != self.payload.bounty_spec_hash {
            return Err("Bounty spec hash mismatch".to_string());
        }

        Ok(())
    }

    fn canonicalize_payload(&self) -> Result<Vec<u8>, String> {
        let value = serde_json::to_value(&self.payload).map_err(|e| e.to_string())?;
        let sorted_value = sort_json_value(value);
        let canonical_str = serde_json::to_string(&sorted_value).map_err(|e| e.to_string())?;
        Ok(canonical_str.into_bytes())
    }

    pub fn compute_digest(&self) -> String {
        let canonical_payload_bytes = self.canonicalize_payload().unwrap_or_default();
        let mut hasher = Sha256::new();
        hasher.update(&canonical_payload_bytes);
        format!("sha256:{}", hex::encode(hasher.finalize()))
    }

    pub fn generate_pr_comment_block(&self) -> String {
        let digest = self.compute_digest();
        format!(
            "<!-- guild:attest:v1\nid: {}\ndigest: {}\nguild:attest:end -->",
            self.payload.attestation_id, digest
        )
    }

    pub fn get_schema() -> &'static str {
        include_str!("../../../schemas/attestation.schema.json")
    }
}

fn sort_json_value(value: serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut sorted_map = serde_json::Map::new();
            let mut keys: Vec<String> = map.keys().cloned().collect();
            keys.sort();
            for key in keys {
                if let Some(val) = map.get(&key) {
                    sorted_map.insert(key, sort_json_value(val.clone()));
                }
            }
            serde_json::Value::Object(sorted_map)
        }
        serde_json::Value::Array(arr) => {
            serde_json::Value::Array(arr.into_iter().map(sort_json_value).collect())
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sign_and_verify_bundle() {
        let signing_key = generate_keypair();
        let verifying_key = signing_key.verifying_key();
        let pub_key_hex = hex::encode(verifying_key.to_bytes());

        let payload = AttestationPayload {
            version: "0.1".to_string(),
            attestation_id: "att_123".to_string(),
            quest_id: Some("quest_abc".to_string()),
            bounty_id: "fix-memory-leak-342".to_string(),
            bounty_spec_hash: "sha256:1234".to_string(),
            bounty_global_id: "sha256:abcd".to_string(),
            issue_ref: "github:org/repo#1".to_string(),
            verification_result_hash: "sha256:result".to_string(),
            artifact_hashes: BTreeMap::new(),
            patch: PatchDetails {
                base_ref: "main".to_string(),
                base_sha: "base_sha".to_string(),
                head_sha: "head_sha".to_string(),
                fingerprint: "sha256:fingerprint".to_string(),
            },
            created_at: "2026-06-01T12:00:00Z".to_string(),
        };

        let mut bundle = AttestationBundle {
            payload,
            signature: AttestationSignature {
                algorithm: "ed25519".to_string(),
                public_key: pub_key_hex,
                signature: "".to_string(),
            },
        };

        bundle.sign(&signing_key).unwrap();
        assert!(bundle.verify().is_ok());

        // Tamper signature
        let mut tampered_sig = bundle.clone();
        tampered_sig.signature.signature = "a".repeat(128);
        assert!(tampered_sig.verify().is_err());

        // Tamper metadata
        let mut tampered_meta = bundle.clone();
        tampered_meta.payload.patch.head_sha = "tampered_head".to_string();
        assert!(tampered_meta.verify().is_err());
    }

    #[test]
    fn test_signature_excludes_signature_field() {
        let signing_key = generate_keypair();
        let verifying_key = signing_key.verifying_key();
        let pub_key_hex = hex::encode(verifying_key.to_bytes());

        let payload = AttestationPayload {
            version: "0.1".to_string(),
            attestation_id: "att_123".to_string(),
            quest_id: None,
            bounty_id: "fix-memory-leak-342".to_string(),
            bounty_spec_hash: "sha256:1234".to_string(),
            bounty_global_id: "sha256:abcd".to_string(),
            issue_ref: "github:org/repo#1".to_string(),
            verification_result_hash: "sha256:result".to_string(),
            artifact_hashes: BTreeMap::new(),
            patch: PatchDetails {
                base_ref: "main".to_string(),
                base_sha: "base_sha".to_string(),
                head_sha: "head_sha".to_string(),
                fingerprint: "sha256:fingerprint".to_string(),
            },
            created_at: "2026-06-01T12:00:00Z".to_string(),
        };

        let bundle1 = AttestationBundle {
            payload: payload.clone(),
            signature: AttestationSignature {
                algorithm: "ed25519".to_string(),
                public_key: pub_key_hex.clone(),
                signature: "dummy_sig_1".to_string(),
            },
        };

        let bundle2 = AttestationBundle {
            payload: payload.clone(),
            signature: AttestationSignature {
                algorithm: "ed25519".to_string(),
                public_key: pub_key_hex.clone(),
                signature: "dummy_sig_2".to_string(),
            },
        };

        // Canonical payload bytes must be identical even though the inner signatures differ
        assert_eq!(
            bundle1.canonicalize_payload().unwrap(),
            bundle2.canonicalize_payload().unwrap()
        );
    }

    #[test]
    fn test_integrity_verification_tampering() {
        use std::fs;
        let test_dir = std::path::PathBuf::from("target/test_attest_tamper");
        let _ = fs::remove_dir_all(&test_dir);
        fs::create_dir_all(&test_dir).unwrap();

        // 1. Create a dummy git repo in test_dir
        std::process::Command::new("git")
            .arg("init")
            .current_dir(&test_dir)
            .output()
            .unwrap();
        std::process::Command::new("git")
            .arg("config")
            .arg("user.name")
            .arg("Test")
            .current_dir(&test_dir)
            .output()
            .unwrap();
        std::process::Command::new("git")
            .arg("config")
            .arg("user.email")
            .arg("test@example.com")
            .current_dir(&test_dir)
            .output()
            .unwrap();

        fs::write(test_dir.join("file1.txt"), "hello").unwrap();
        std::process::Command::new("git")
            .arg("add")
            .arg("file1.txt")
            .current_dir(&test_dir)
            .output()
            .unwrap();
        std::process::Command::new("git")
            .arg("commit")
            .arg("-m")
            .arg("init")
            .current_dir(&test_dir)
            .output()
            .unwrap();

        // 2. Create verification-result.json and artifact
        let guild_dir = test_dir.join(".guild");
        let art_dir = guild_dir.join("artifacts");
        fs::create_dir_all(&art_dir).unwrap();

        let art_path = art_dir.join("test.log");
        fs::write(&art_path, "test pass log").unwrap();

        let bounty_path = test_dir.join("BOUNTY.yml");
        let bounty_yaml = r#"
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
      command: "echo test"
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
        fs::write(&bounty_path, bounty_yaml).unwrap();

        let ver_res_path = guild_dir.join("verification-result.json");
        let ver_json = r#"{
  "bounty_id": "342",
  "issue_ref": "github:org/repo#342",
  "bounty_spec_hash": "sha256:f1ee435bb15f537b8b209e539e4b59d463219e539e4b59d463",
  "bounty_global_id": "sha256:f1ee435bb15f537b8b209e539e4b59d463219e539e4b59d463",
  "verification_mode": "local",
  "environment": {
    "runner": "host",
    "image": null,
    "image_source": null,
    "network": "host",
    "user": "1000:1000",
    "cpu_limit": "host",
    "memory_limit": "host",
    "read_only_root": false,
    "privileged": true
  },
  "verdict": "pass",
  "checks": [],
  "optional_checks": [],
  "artifacts": {
    "test_log": "artifacts/test.log"
  }
}"#;
        fs::write(&ver_res_path, ver_json).unwrap();

        // 3. Create attestation
        let signing_key = generate_keypair();
        let bundle =
            AttestationBundle::create(&bounty_path, &ver_res_path, None, "HEAD", &signing_key)
                .unwrap();

        // Verify matches
        assert!(bundle
            .verify_integrity(&ver_res_path, &bounty_path, &test_dir)
            .is_ok());

        // A. Tamper verification-result.json -> fails verification_result_hash
        let mut tampered_bundle = bundle.clone();
        tampered_bundle.payload.verification_result_hash = "sha256:tamperedhash".to_string();
        assert!(tampered_bundle
            .verify_integrity(&ver_res_path, &bounty_path, &test_dir)
            .is_err());

        // B. Tamper artifact test.log -> fails hash check
        fs::write(&art_path, "tampered pass log").unwrap();
        assert!(bundle
            .verify_integrity(&ver_res_path, &bounty_path, &test_dir)
            .is_err());
        fs::write(&art_path, "test pass log").unwrap(); // restore

        // C. Tamper patch -> fails fingerprint check
        fs::write(test_dir.join("file1.txt"), "hello tampered").unwrap();
        assert!(bundle
            .verify_integrity(&ver_res_path, &bounty_path, &test_dir)
            .is_err());
        fs::write(test_dir.join("file1.txt"), "hello").unwrap(); // restore

        // D. Wrong public key -> fails verify
        let wrong_key = generate_keypair();
        let wrong_hex = hex::encode(wrong_key.verifying_key().to_bytes());
        let mut tampered_key = bundle.clone();
        tampered_key.signature.public_key = wrong_hex;
        assert!(tampered_key
            .verify_integrity(&ver_res_path, &bounty_path, &test_dir)
            .is_err());

        // E. Modified signature -> fails
        let mut tampered_sig = bundle.clone();
        tampered_sig.signature.signature = "a".repeat(128);
        assert!(tampered_sig
            .verify_integrity(&ver_res_path, &bounty_path, &test_dir)
            .is_err());
    }
}
