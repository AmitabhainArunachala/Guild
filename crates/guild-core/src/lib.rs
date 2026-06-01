use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum VerificationVerdict {
    Pass,
    Fail,
    Partial,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    Pass,
    Fail,
    Skipped,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum QuestState {
    Claimed,
    Verified,
    Attested,
    PrDryRun,
    Abandoned,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct CheckResult {
    pub r#type: String,
    pub status: CheckStatus,
    pub duration_ms: u128,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines_changed: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files_changed: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct VerificationEnvironment {
    pub runner: String,
    pub image: Option<String>,
    pub image_source: Option<String>,
    pub network: String,
    pub user: String,
    pub cpu_limit: String,
    pub memory_limit: String,
    pub read_only_root: bool,
    pub privileged: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct VerificationResult {
    pub bounty_id: String,
    pub issue_ref: String,
    pub bounty_spec_hash: String,
    pub bounty_global_id: String,
    pub verification_mode: String,
    pub environment: VerificationEnvironment,
    pub verdict: VerificationVerdict,
    pub checks: Vec<CheckResult>,
    pub optional_checks: Vec<CheckResult>,
    pub artifacts: HashMap<String, String>,
}
