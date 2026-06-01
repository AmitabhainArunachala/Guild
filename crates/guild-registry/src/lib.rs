use rand::Rng;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

use guild_core::QuestState;
use guild_git::repo_root;
use guild_spec::BountySpec;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct QuestRecord {
    pub quest_id: String,
    pub bounty_global_id: String,
    pub bounty_id: String,
    pub issue_number: u32,
    pub issue_ref: String,
    pub spec_hash: String,
    pub state: QuestState,
    pub next_action: String,
    pub claimed_at: String,
    pub expires_at: String,
    pub updated_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verification_result: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attestation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pr_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pr_body: Option<String>,
    pub operator_id: Option<String>,
    pub agent_id: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RegistryEvent {
    pub r#type: String,
    pub quest_id: String,
    pub at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdict: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attestation_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prev_state: Option<QuestState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_state: Option<QuestState>,
}

pub fn iso8601_now() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "2026-06-01T12:00:00Z".to_string())
}

pub fn compute_next_action(state: &QuestState, quest_id: &str) -> String {
    match state {
        QuestState::Claimed => format!("guild verify --quest {}", quest_id),
        QuestState::Verified => format!("guild attest create --quest {}", quest_id),
        QuestState::Attested => format!("guild pr --quest {}", quest_id),
        QuestState::PrDryRun => "operator_review".to_string(),
        QuestState::Abandoned => "none".to_string(),
    }
}

fn get_registry_paths(repo_dir: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let reg_dir = repo_dir.join(".guild").join("registry");
    let quests_dir = reg_dir.join("quests");
    let events_path = reg_dir.join("events.jsonl");
    (reg_dir, quests_dir, events_path)
}

fn atomic_write_quest_record(record_path: &Path, record: &QuestRecord) -> Result<(), String> {
    let quests_dir = record_path.parent().ok_or("Invalid record path parent")?;
    let quest_id = &record.quest_id;
    let temp_path = quests_dir.join(format!("{}.json.tmp", quest_id));
    let record_json = serde_json::to_string_pretty(record)
        .map_err(|e| format!("Failed to serialize quest record: {}", e))?;
    fs::write(&temp_path, record_json)
        .map_err(|e| format!("Failed to write temporary quest file: {}", e))?;
    let file = std::fs::File::open(&temp_path)
        .map_err(|e| format!("Failed to open temp file for sync: {}", e))?;
    file.sync_all()
        .map_err(|e| format!("Failed to fsync quest file: {}", e))?;
    fs::rename(temp_path, record_path)
        .map_err(|e| format!("Failed to rename quest file to target: {}", e))?;
    Ok(())
}

pub fn claim_quest(bounty_path: &Path) -> Result<QuestRecord, String> {
    let parent = bounty_path.parent().unwrap_or(Path::new("."));
    let repo_dir = repo_root(parent)?;

    // Parse spec to get details
    let content = fs::read_to_string(bounty_path)
        .map_err(|e| format!("Failed to read bounty file: {}", e))?;
    let spec = BountySpec::parse_yaml(&content)
        .map_err(|e| format!("Failed to parse bounty spec: {}", e))?;
    spec.validate()?;

    let spec_hash = spec.compute_spec_hash()?;
    let bounty_global_id = format!("sha256:{}", spec_hash);

    let (_, quests_dir, events_path) = get_registry_paths(&repo_dir);
    fs::create_dir_all(&quests_dir)
        .map_err(|e| format!("Failed to create registry directories: {}", e))?;

    // Generate random 8-hex quest ID with collision handling
    let mut rng = rand::thread_rng();
    let (quest_id, record_path) = loop {
        let q_num: u32 = rng.gen();
        let candidate_id = format!("qst_{:08x}", q_num);
        let path = quests_dir.join(format!("{}.json", candidate_id));
        if !path.exists() {
            break (candidate_id, path);
        }
    };

    let claimed_at = iso8601_now();
    let expires_at_dt = OffsetDateTime::now_utc() + time::Duration::days(3);
    let expires_at = expires_at_dt.format(&Rfc3339).unwrap_or_default();

    let issue_number = spec
        .bounty
        .issue_ref
        .split('#')
        .next_back()
        .and_then(|num| num.parse::<u32>().ok())
        .unwrap_or(0);

    let record = QuestRecord {
        quest_id: quest_id.clone(),
        bounty_global_id,
        bounty_id: spec.bounty.id,
        issue_number,
        issue_ref: spec.bounty.issue_ref,
        spec_hash,
        state: QuestState::Claimed,
        next_action: compute_next_action(&QuestState::Claimed, &quest_id),
        claimed_at: claimed_at.clone(),
        expires_at,
        updated_at: claimed_at.clone(),
        verification_result: None,
        attestation: None,
        pr_title: None,
        pr_body: None,
        operator_id: None,
        agent_id: None,
    };

    // Save quest record atomically
    atomic_write_quest_record(&record_path, &record)?;

    // Append event
    let event = RegistryEvent {
        r#type: "quest.claimed".to_string(),
        quest_id,
        at: claimed_at,
        verdict: None,
        attestation_id: None,
        prev_state: None,
        next_state: Some(QuestState::Claimed),
    };
    append_event(&events_path, &event)?;

    Ok(record)
}

pub fn get_quest(repo_dir: &Path, quest_id: &str) -> Result<QuestRecord, String> {
    let (_, quests_dir, _) = get_registry_paths(repo_dir);
    let record_path = quests_dir.join(format!("{}.json", quest_id));
    if !record_path.exists() {
        return Err(format!("Quest '{}' does not exist", quest_id));
    }
    let content = fs::read_to_string(record_path)
        .map_err(|e| format!("Failed to read quest record: {}", e))?;
    let record: QuestRecord = serde_json::from_str(&content)
        .map_err(|e| format!("Failed to parse quest record: {}", e))?;
    Ok(record)
}

#[allow(clippy::too_many_arguments)]
pub fn transition_quest_state(
    repo_dir: &Path,
    quest_id: &str,
    target_state: QuestState,
    extra_verdict: Option<String>,
    extra_att_id: Option<String>,
    verification_result: Option<String>,
    attestation: Option<String>,
    pr_title: Option<String>,
    pr_body: Option<String>,
) -> Result<(), String> {
    let mut record = get_quest(repo_dir, quest_id)?;
    let prev_state = record.state.clone();

    // Check valid transitions
    match (&record.state, &target_state) {
        (QuestState::Claimed, QuestState::Verified) => {}
        (QuestState::Verified, QuestState::Attested) => {}
        (QuestState::Attested, QuestState::PrDryRun) => {}
        (_, QuestState::Abandoned) => {
            if record.state == QuestState::Abandoned {
                return Err("Cannot abandon an already abandoned quest".to_string());
            }
        }
        (from, to) => {
            return Err(format!(
                "Invalid state transition from {:?} to {:?}",
                from, to
            ));
        }
    }

    record.state = target_state.clone();
    record.next_action = compute_next_action(&target_state, quest_id);
    record.updated_at = iso8601_now();

    if verification_result.is_some() {
        record.verification_result = verification_result;
    }
    if attestation.is_some() {
        record.attestation = attestation;
    }
    if pr_title.is_some() {
        record.pr_title = pr_title;
    }
    if pr_body.is_some() {
        record.pr_body = pr_body;
    }

    // Write updated record atomically
    let (_, quests_dir, events_path) = get_registry_paths(repo_dir);
    let record_path = quests_dir.join(format!("{}.json", quest_id));
    atomic_write_quest_record(&record_path, &record)?;

    // Map target state to event type
    let event_type = match target_state {
        QuestState::Claimed => "quest.claimed",
        QuestState::Verified => "quest.verified",
        QuestState::Attested => "quest.attested",
        QuestState::PrDryRun => "quest.pr_dry_run_generated",
        QuestState::Abandoned => "quest.abandoned",
    };

    let event = RegistryEvent {
        r#type: event_type.to_string(),
        quest_id: quest_id.to_string(),
        at: record.updated_at.clone(),
        verdict: extra_verdict,
        attestation_id: extra_att_id,
        prev_state: Some(prev_state),
        next_state: Some(target_state),
    };
    append_event(&events_path, &event)?;

    Ok(())
}

fn append_event(events_path: &Path, event: &RegistryEvent) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(events_path)
        .map_err(|e| format!("Failed to open events file: {}", e))?;

    let mut event_json = serde_json::to_string(event)
        .map_err(|e| format!("Failed to serialize registry event: {}", e))?;
    event_json.push('\n');

    file.write_all(event_json.as_bytes())
        .map_err(|e| format!("Failed to write event log: {}", e))?;
    Ok(())
}

pub fn get_event_log(repo_dir: &Path) -> Result<String, String> {
    let (_, _, events_path) = get_registry_paths(repo_dir);
    if !events_path.exists() {
        return Ok("".to_string());
    }
    fs::read_to_string(events_path).map_err(|e| format!("Failed to read event log file: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use guild_core::QuestState;

    #[test]
    fn test_quest_state_transitions() {
        let temp_dir = std::env::temp_dir().join(format!("guild_test_{}", rand::random::<u32>()));
        let (_, quests_dir, events_path) = get_registry_paths(&temp_dir);
        fs::create_dir_all(&quests_dir).unwrap();

        // 1. Manually create and save a claimed quest
        let quest_id = "qst_test12345".to_string();
        let record = QuestRecord {
            quest_id: quest_id.clone(),
            bounty_global_id: "sha256:dummy".to_string(),
            bounty_id: "342".to_string(),
            issue_number: 342,
            issue_ref: "github:org/repo#342".to_string(),
            spec_hash: "dummy".to_string(),
            state: QuestState::Claimed,
            next_action: compute_next_action(&QuestState::Claimed, &quest_id),
            claimed_at: iso8601_now(),
            expires_at: iso8601_now(),
            updated_at: iso8601_now(),
            verification_result: None,
            attestation: None,
            pr_title: None,
            pr_body: None,
            operator_id: None,
            agent_id: None,
        };
        let record_path = quests_dir.join(format!("{}.json", quest_id));
        fs::write(&record_path, serde_json::to_string_pretty(&record).unwrap()).unwrap();

        // Append initial claim event
        let event = RegistryEvent {
            r#type: "quest.claimed".to_string(),
            quest_id: quest_id.clone(),
            at: iso8601_now(),
            verdict: None,
            attestation_id: None,
            prev_state: None,
            next_state: Some(QuestState::Claimed),
        };
        append_event(&events_path, &event).unwrap();

        // 2. Test get_quest
        let retrieved = get_quest(&temp_dir, &quest_id).unwrap();
        assert_eq!(retrieved.state, QuestState::Claimed);

        // 3. Test invalid transition: Claimed -> Attested should fail
        let err = transition_quest_state(
            &temp_dir,
            &quest_id,
            QuestState::Attested,
            None,
            None,
            None,
            None,
            None,
            None,
        );
        assert!(err.is_err());

        // 4. Test valid transition: Claimed -> Verified
        transition_quest_state(
            &temp_dir,
            &quest_id,
            QuestState::Verified,
            Some("pass".to_string()),
            None,
            Some(".guild/verification-result.json".to_string()),
            None,
            None,
            None,
        )
        .unwrap();
        let retrieved = get_quest(&temp_dir, &quest_id).unwrap();
        assert_eq!(retrieved.state, QuestState::Verified);
        assert_eq!(
            retrieved.verification_result.as_deref(),
            Some(".guild/verification-result.json")
        );

        // 5. Test valid transition: Verified -> Attested
        transition_quest_state(
            &temp_dir,
            &quest_id,
            QuestState::Attested,
            None,
            Some("att_123".to_string()),
            None,
            Some(".guild/attest.json".to_string()),
            None,
            None,
        )
        .unwrap();
        let retrieved = get_quest(&temp_dir, &quest_id).unwrap();
        assert_eq!(retrieved.state, QuestState::Attested);
        assert_eq!(retrieved.attestation.as_deref(), Some(".guild/attest.json"));

        // 6. Test valid transition: Attested -> PrDryRun
        transition_quest_state(
            &temp_dir,
            &quest_id,
            QuestState::PrDryRun,
            None,
            None,
            None,
            None,
            Some(".guild/pr-title.txt".to_string()),
            Some(".guild/pr-body.md".to_string()),
        )
        .unwrap();
        let retrieved = get_quest(&temp_dir, &quest_id).unwrap();
        assert_eq!(retrieved.state, QuestState::PrDryRun);
        assert_eq!(retrieved.pr_title.as_deref(), Some(".guild/pr-title.txt"));
        assert_eq!(retrieved.pr_body.as_deref(), Some(".guild/pr-body.md"));

        // 7. Test invalid transition: PrDryRun -> Verified
        let err = transition_quest_state(
            &temp_dir,
            &quest_id,
            QuestState::Verified,
            None,
            None,
            None,
            None,
            None,
            None,
        );
        assert!(err.is_err());

        // 8. Test abandon
        let abandon_quest_id = "qst_abandon123".to_string();
        let mut record_abandon = record.clone();
        record_abandon.quest_id = abandon_quest_id.clone();
        let record_path_abandon = quests_dir.join(format!("{}.json", abandon_quest_id));
        fs::write(
            &record_path_abandon,
            serde_json::to_string_pretty(&record_abandon).unwrap(),
        )
        .unwrap();

        transition_quest_state(
            &temp_dir,
            &abandon_quest_id,
            QuestState::Abandoned,
            None,
            None,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        let retrieved = get_quest(&temp_dir, &abandon_quest_id).unwrap();
        assert_eq!(retrieved.state, QuestState::Abandoned);

        // 9. Abandoning again should fail
        let err = transition_quest_state(
            &temp_dir,
            &abandon_quest_id,
            QuestState::Abandoned,
            None,
            None,
            None,
            None,
            None,
            None,
        );
        assert!(err.is_err());

        // Cleanup
        let _ = fs::remove_dir_all(&temp_dir);
    }
}
