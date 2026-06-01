use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const MAX_TEST_TIMEOUT_SECONDS: u32 = 3_600;

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct BountySpec {
    pub version: String,
    pub bounty: Bounty,
    pub claim_policy: ClaimPolicy,
    pub agent_policy: AgentPolicy,
    pub acceptance_criteria: AcceptanceCriteria,
    pub verification: Verification,
    pub payout: Payout,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Bounty {
    pub id: String,
    pub issue_ref: String,
    pub title: String,
    pub description: Option<String>,
    pub amount: String,
    pub currency: String,
    pub difficulty: String,
    pub expected_effort_hours: Option<f64>,
    pub tags: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct ClaimPolicy {
    pub max_total_attempts: u32,
    pub max_concurrent_claims: u32,
    pub cooling_period_hours: u32,
    pub dispute_window_hours: u32,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct AgentPolicy {
    pub allow_autonomous: bool,
    pub require_attestation: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct AcceptanceCriteria {
    pub tests: Vec<TestCriteria>,
    pub diff_limit: Option<DiffLimit>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct TestCriteria {
    pub name: String,
    pub command: String,
    pub timeout_seconds: u32,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct DiffLimit {
    pub max_files: Option<u32>,
    pub max_lines_added: Option<u32>,
    pub max_lines_removed: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Verification {
    pub sandbox: Sandbox,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Sandbox {
    pub network: String,
    pub read_only_root: bool,
    pub cpu_limit: String,
    pub memory_limit: String,
    pub image: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Payout {
    pub trigger: String,
}

impl BountySpec {
    pub fn parse_yaml(content: &str) -> Result<Self, String> {
        serde_yaml::from_str(content).map_err(|e| e.to_string())
    }

    pub fn validate(&self) -> Result<(), String> {
        // 1. Issue ref validation
        let re = Regex::new(r"^github:[a-zA-Z0-9_.-]+/[a-zA-Z0-9_.-]+#\d+$").unwrap();
        if !re.is_match(&self.bounty.issue_ref) {
            return Err(format!(
                "Invalid issue_ref syntax: {}",
                self.bounty.issue_ref
            ));
        }

        // 2. Amount > 0
        let amount_val: f64 = self
            .bounty
            .amount
            .parse()
            .map_err(|_| format!("Invalid amount representation: {}", self.bounty.amount))?;
        if amount_val <= 0.0 {
            return Err("Amount must be greater than zero".to_string());
        }

        // 3. Difficulty enum
        match self.bounty.difficulty.as_str() {
            "easy" | "medium" | "hard" => {}
            other => return Err(format!("Invalid difficulty: {}", other)),
        }

        // 4. Sandbox network mode
        match self.verification.sandbox.network.as_str() {
            "none" | "limited" | "full" => {}
            other => return Err(format!("Invalid network mode: {}", other)),
        }

        // 5. Claim policy constraints
        if self.claim_policy.max_total_attempts < self.claim_policy.max_concurrent_claims {
            return Err("max_total_attempts cannot be less than max_concurrent_claims".to_string());
        }
        if self.claim_policy.cooling_period_hours < self.claim_policy.dispute_window_hours {
            return Err(
                "cooling_period_hours cannot be less than dispute_window_hours".to_string(),
            );
        }

        // 6. Test criteria validation
        if self.acceptance_criteria.tests.is_empty() {
            return Err("At least one test criterion must be specified".to_string());
        }
        for test in &self.acceptance_criteria.tests {
            if test.command.trim().is_empty() {
                return Err("Test command cannot be empty".to_string());
            }
            if test.timeout_seconds == 0 {
                return Err("Test timeout_seconds must be greater than zero".to_string());
            }
            if test.timeout_seconds > MAX_TEST_TIMEOUT_SECONDS {
                return Err(format!(
                    "Test timeout_seconds cannot exceed {} seconds",
                    MAX_TEST_TIMEOUT_SECONDS
                ));
            }
        }

        // 7. DiffLimit checks
        if let Some(ref diff) = self.acceptance_criteria.diff_limit {
            if let Some(max_f) = diff.max_files {
                if max_f == 0 {
                    return Err("max_files must be greater than zero".to_string());
                }
            }
        }

        // 8. Payout trigger validation
        match self.payout.trigger.as_str() {
            "merge" | "approval" => {}
            other => return Err(format!("Invalid payout trigger: {}", other)),
        }

        Ok(())
    }

    pub fn validation_warnings(&self) -> Vec<String> {
        let mut warnings = Vec::new();

        if let Some(image) = self.verification.sandbox.image.as_deref() {
            if image_uses_unpinned_tag(image) {
                warnings.push(format!(
                    "Sandbox image '{}' is not pinned; use a specific tag or digest for attestation-grade verification",
                    image
                ));
            }
        }

        warnings
    }

    pub fn canonicalize(&self) -> Result<String, String> {
        let value = serde_json::to_value(self).map_err(|e| e.to_string())?;
        let sorted_value = sort_json_value(value);
        serde_json::to_string(&sorted_value).map_err(|e| e.to_string())
    }

    pub fn compute_spec_hash(&self) -> Result<String, String> {
        let canonical = self.canonicalize()?;
        let mut hasher = Sha256::new();
        hasher.update(self.bounty.issue_ref.as_bytes());
        hasher.update(canonical.as_bytes());
        Ok(hex::encode(hasher.finalize()))
    }

    pub fn get_schema() -> &'static str {
        include_str!("../../../schemas/bounty.schema.json")
    }
}

fn image_uses_unpinned_tag(image: &str) -> bool {
    image.ends_with(":latest") || !image.contains(':')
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

pub fn sanitize_branch_name(id: &str) -> String {
    let mut clean = String::new();
    for c in id.chars() {
        if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' {
            clean.push(c);
        } else {
            clean.push('-');
        }
    }
    while clean.contains("..") {
        clean = clean.replace("..", "-");
    }
    while clean.contains("--") {
        clean = clean.replace("--", "-");
    }
    let clean = clean.trim_matches(|c| c == '.' || c == '-' || c == '/');
    if clean.is_empty() {
        "safe-bounty-id".to_string()
    } else {
        clean.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn test_sanitize_branch_name() {
        assert_eq!(sanitize_branch_name("../../evil branch"), "evil-branch");
        assert_eq!(sanitize_branch_name("normal_id-123"), "normal_id-123");
        assert_eq!(sanitize_branch_name("."), "safe-bounty-id");
        assert_eq!(sanitize_branch_name("a..b"), "a-b");
    }

    const VALID_YAML: &str = r#"
version: "0.1"
bounty:
  id: "342"
  issue_ref: "github:org/repo#342"
  title: "Fix memory leak in parser"
  amount: "100.00"
  currency: "USD"
  difficulty: "medium"
  tags:
    - "rust"
claim_policy:
  max_total_attempts: 3
  max_concurrent_claims: 1
  cooling_period_hours: 24
  dispute_window_hours: 12
agent_policy:
  allow_autonomous: false
  require_attestation: true
acceptance_criteria:
  tests:
    - name: "Run test suite"
      command: "cargo test"
      timeout_seconds: 60
verification:
  sandbox:
    network: "none"
    read_only_root: true
    cpu_limit: "2"
    memory_limit: "4g"
payout:
  trigger: "merge"
"#;

    const REORDERED_YAML: &str = r#"
payout:
  trigger: "merge"
version: "0.1"
bounty:
  tags:
    - "rust"
  id: "342"
  issue_ref: "github:org/repo#342"
  title: "Fix memory leak in parser"
  amount: "100.00"
  currency: "USD"
  difficulty: "medium"
claim_policy:
  cooling_period_hours: 24
  dispute_window_hours: 12
  max_total_attempts: 3
  max_concurrent_claims: 1
agent_policy:
  require_attestation: true
  allow_autonomous: false
acceptance_criteria:
  tests:
    - command: "cargo test"
      name: "Run test suite"
      timeout_seconds: 60
verification:
  sandbox:
    read_only_root: true
    network: "none"
    cpu_limit: "2"
    memory_limit: "4g"
"#;

    const COMMENTED_YAML: &str = r#"
# Global configuration
version: "0.1"
bounty:
  id: "342" # local identifier
  issue_ref: "github:org/repo#342"
  title: "Fix memory leak in parser"
  amount: "100.00"
  currency: "USD"
  difficulty: "medium"
  tags:
    - "rust"
claim_policy:
  max_total_attempts: 3
  max_concurrent_claims: 1
  cooling_period_hours: 24
  dispute_window_hours: 12
agent_policy:
  allow_autonomous: false
  require_attestation: true
acceptance_criteria:
  tests:
    - name: "Run test suite"
      command: "cargo test"
      timeout_seconds: 60
verification:
  sandbox:
    network: "none"
    read_only_root: true
    cpu_limit: "2"
    memory_limit: "4g"
payout:
  trigger: "merge"
"#;

    #[test]
    fn test_valid_parsing_and_validation() {
        let spec = BountySpec::parse_yaml(VALID_YAML).unwrap();
        assert!(spec.validate().is_ok());
    }

    #[test]
    fn test_invalid_issue_ref() {
        let mut spec = BountySpec::parse_yaml(VALID_YAML).unwrap();
        spec.bounty.issue_ref = "invalid-ref".to_string();
        assert!(spec.validate().is_err());
    }

    #[test]
    fn test_invalid_amount() {
        let mut spec = BountySpec::parse_yaml(VALID_YAML).unwrap();
        spec.bounty.amount = "-5.00".to_string();
        assert!(spec.validate().is_err());
    }

    #[test]
    fn test_invalid_claim_policy() {
        let mut spec = BountySpec::parse_yaml(VALID_YAML).unwrap();
        spec.claim_policy.max_total_attempts = 1;
        spec.claim_policy.max_concurrent_claims = 2;
        assert!(spec.validate().is_err());
    }

    #[test]
    fn test_snapshot_canonical_json() {
        let spec = BountySpec::parse_yaml(VALID_YAML).unwrap();
        let canonical = spec.canonicalize().unwrap();
        let expected_snapshot = r#"{"acceptance_criteria":{"diff_limit":null,"tests":[{"command":"cargo test","name":"Run test suite","timeout_seconds":60}]},"agent_policy":{"allow_autonomous":false,"require_attestation":true},"bounty":{"amount":"100.00","currency":"USD","description":null,"difficulty":"medium","expected_effort_hours":null,"id":"342","issue_ref":"github:org/repo#342","tags":["rust"],"title":"Fix memory leak in parser"},"claim_policy":{"cooling_period_hours":24,"dispute_window_hours":12,"max_concurrent_claims":1,"max_total_attempts":3},"payout":{"trigger":"merge"},"verification":{"sandbox":{"cpu_limit":"2","image":null,"memory_limit":"4g","network":"none","read_only_root":true}},"version":"0.1"}"#;
        assert_eq!(canonical, expected_snapshot);
    }

    #[test]
    fn test_hash_stability_across_formatting() {
        let spec1 = BountySpec::parse_yaml(VALID_YAML).unwrap();
        let spec2 = BountySpec::parse_yaml(REORDERED_YAML).unwrap();
        let spec3 = BountySpec::parse_yaml(COMMENTED_YAML).unwrap();

        let hash1 = spec1.compute_spec_hash().unwrap();
        let hash2 = spec2.compute_spec_hash().unwrap();
        let hash3 = spec3.compute_spec_hash().unwrap();

        assert_eq!(hash1, hash2);
        assert_eq!(hash1, hash3);
    }

    #[test]
    fn test_semantic_hash_difference() {
        let spec1 = BountySpec::parse_yaml(VALID_YAML).unwrap();
        let mut spec2 = BountySpec::parse_yaml(VALID_YAML).unwrap();
        spec2.bounty.amount = "101.00".to_string();

        let hash1 = spec1.compute_spec_hash().unwrap();
        let hash2 = spec2.compute_spec_hash().unwrap();

        assert_ne!(hash1, hash2);
    }

    #[test]
    fn test_unknown_fields_rejected() {
        let yaml_with_unknown = r#"
version: "0.1"
bounty:
  id: "342"
  issue_ref: "github:org/repo#342"
  title: "Fix memory leak in parser"
  amount: "100.00"
  currency: "USD"
  difficulty: "medium"
  tags:
    - "rust"
  made_up_field: "lol"
claim_policy:
  max_total_attempts: 3
  max_concurrent_claims: 1
  cooling_period_hours: 24
  dispute_window_hours: 12
agent_policy:
  allow_autonomous: false
  require_attestation: true
acceptance_criteria:
  tests:
    - name: "Run test suite"
      command: "cargo test"
      timeout_seconds: 60
verification:
  sandbox:
    network: "none"
    read_only_root: true
    cpu_limit: "2"
    memory_limit: "4g"
payout:
  trigger: "merge"
"#;
        let parsed = BountySpec::parse_yaml(yaml_with_unknown);
        assert!(parsed.is_err());
    }

    #[test]
    fn test_type_specific_validation() {
        // Missing command in test
        let yaml_missing_command = r#"
version: "0.1"
bounty:
  id: "342"
  issue_ref: "github:org/repo#342"
  title: "Fix memory leak in parser"
  amount: "100.00"
  currency: "USD"
  difficulty: "medium"
  tags:
    - "rust"
claim_policy:
  max_total_attempts: 3
  max_concurrent_claims: 1
  cooling_period_hours: 24
  dispute_window_hours: 12
agent_policy:
  allow_autonomous: false
  require_attestation: true
acceptance_criteria:
  tests:
    - name: "Run test suite"
      timeout_seconds: 60
verification:
  sandbox:
    network: "none"
    read_only_root: true
    cpu_limit: "2"
    memory_limit: "4g"
payout:
  trigger: "merge"
"#;
        assert!(BountySpec::parse_yaml(yaml_missing_command).is_err());

        // Empty command string
        let mut spec = BountySpec::parse_yaml(VALID_YAML).unwrap();
        spec.acceptance_criteria.tests[0].command = "   ".to_string();
        assert!(spec.validate().is_err());

        // Zero timeout
        let mut spec = BountySpec::parse_yaml(VALID_YAML).unwrap();
        spec.acceptance_criteria.tests[0].timeout_seconds = 0;
        assert!(spec.validate().is_err());
    }

    fn invalid_fixture_path(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/invalid-fixtures")
            .join(name)
    }

    fn read_invalid_fixture(name: &str) -> String {
        fs::read_to_string(invalid_fixture_path(name)).unwrap()
    }

    #[test]
    fn test_invalid_fixture_files_cover_expected_errors() {
        let missing_title = BountySpec::parse_yaml(&read_invalid_fixture("missing-title.yml"));
        assert!(missing_title.unwrap_err().contains("missing field `title`"));

        let negative_amount =
            BountySpec::parse_yaml(&read_invalid_fixture("negative-amount.yml")).unwrap();
        assert!(negative_amount
            .validate()
            .unwrap_err()
            .contains("greater than zero"));

        let excessive_timeout =
            BountySpec::parse_yaml(&read_invalid_fixture("excessive-timeout.yml")).unwrap();
        assert!(excessive_timeout
            .validate()
            .unwrap_err()
            .contains("cannot exceed"));

        let empty_tests = BountySpec::parse_yaml(&read_invalid_fixture("empty-tests.yml")).unwrap();
        assert!(empty_tests
            .validate()
            .unwrap_err()
            .contains("At least one test"));

        let invalid_issue_ref =
            BountySpec::parse_yaml(&read_invalid_fixture("invalid-issue-ref.yml")).unwrap();
        assert!(invalid_issue_ref
            .validate()
            .unwrap_err()
            .contains("Invalid issue_ref"));
    }

    #[test]
    fn test_latest_image_fixture_validates_with_warning() {
        let spec =
            BountySpec::parse_yaml(&read_invalid_fixture("latest-image-warning.yml")).unwrap();

        assert!(spec.validate().is_ok());
        let warnings = spec.validation_warnings();
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("python:latest"));
        assert!(warnings[0].contains("not pinned"));
    }
}
