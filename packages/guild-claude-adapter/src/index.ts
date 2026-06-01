import { Guild } from 'guild-agent-sdk';
import * as fs from 'fs';
import * as path from 'path';

export interface AdapterOptions {
  bountyPath: string;
  maxAttempts: number;
  maxMinutes: number;
  operatorKeyPath?: string;
  baseRef?: string;
}

export type AdapterFailureReason =
  | 'success'
  | 'verification_failed'
  | 'budget_exhausted'
  | 'timeout'
  | 'agent_error'
  | 'guild_cli_error'
  | 'operator_approval_required';

export interface AdapterResult {
  success: boolean;
  attemptsUsed: number;
  minutesUsed: number;
  verdict: 'pass' | 'fail';
  failureReason: AdapterFailureReason;
  prTitle?: string;
  prBody?: string;
  branchName?: string;
  error?: string;
}

export class ClaudeAdapter {
  private guild: Guild;

  constructor(binPath?: string) {
    this.guild = new Guild(binPath);
  }

  /**
   * Run the developer execution loop:
   * 1. Validate BOUNTY.yml
   * 2. Start attempt loop
   * 3. Invoke sandbox verify
   * 4. Feed hints back (mocked in adapter, implemented by actual AI integrations)
   * 5. Generate signed attestation & PR dry-run
   */
  public async executeBounty(options: AdapterOptions): Promise<AdapterResult> {
    const startTime = Date.now();
    const bountyAbsPath = path.resolve(options.bountyPath);

    // 1. Validate bounty file
    if (!this.guild.bounty.validate(bountyAbsPath)) {
      return {
        success: false,
        attemptsUsed: 0,
        minutesUsed: 0,
        verdict: 'fail',
        failureReason: 'guild_cli_error',
        error: 'Bounty specification is invalid'
      };
    }

    const base = options.baseRef || 'main';
    const keyPath = options.operatorKeyPath || path.resolve('.guild/keys/operator.ed25519');

    let attempts = 0;
    while (attempts < options.maxAttempts) {
      attempts++;

      // Check time limit
      const elapsedMinutes = (Date.now() - startTime) / 60000;
      if (elapsedMinutes >= options.maxMinutes) {
        return {
          success: false,
          attemptsUsed: attempts,
          minutesUsed: elapsedMinutes,
          verdict: 'fail',
          failureReason: 'timeout',
          error: 'Time limit budget exceeded'
        };
      }

      console.log(`[Guild Claude Adapter] Attempt ${attempts}/${options.maxAttempts}...`);

      // Run verify in sandbox
      let verResult: any;
      try {
        verResult = this.guild.verify({
          mode: 'sandbox',
          bounty: bountyAbsPath,
          base: base
        });
      } catch (err: any) {
        try {
          const parsed = JSON.parse(err.message);
          if (parsed && parsed.verdict) {
            verResult = parsed;
          }
        } catch (_) {}

        if (!verResult) {
          console.error(`[Guild Claude Adapter] Sandbox verify crashed: ${err.message}`);
          return {
            success: false,
            attemptsUsed: attempts,
            minutesUsed: elapsedMinutes,
            verdict: 'fail',
            failureReason: 'guild_cli_error',
            error: err.message
          };
        }
      }

      if (verResult.verdict === 'pass') {
        console.log(`[Guild Claude Adapter] Verification PASSED on attempt ${attempts}. Generating attestation...`);

        try {
          // Generate key if missing
          if (!fs.existsSync(keyPath)) {
            this.guild.attest.keygen(keyPath);
          }

          const verResultJsonPath = path.resolve(path.dirname(bountyAbsPath), '../../.guild/verification-result.json');
          const attestJsonPath = path.resolve(path.dirname(bountyAbsPath), '../../.guild/attest.json');

          // Create attestation
          const bundle = this.guild.attest.create({
            bounty: bountyAbsPath,
            verification: verResultJsonPath,
            base: base,
            out: attestJsonPath,
            key: keyPath
          });

          // Create PR dry-run
          const prDryRun = this.guild.pr.dryRun({
            bounty: bountyAbsPath,
            attestation: attestJsonPath,
            verification: verResultJsonPath
          });

          const finalElapsed = (Date.now() - startTime) / 60000;
          return {
            success: true,
            attemptsUsed: attempts,
            minutesUsed: finalElapsed,
            verdict: 'pass',
            failureReason: 'success',
            prTitle: prDryRun.title,
            prBody: prDryRun.body,
            branchName: prDryRun.branch
          };
        } catch (err: any) {
          return {
            success: false,
            attemptsUsed: attempts,
            minutesUsed: elapsedMinutes,
            verdict: 'fail',
            failureReason: 'guild_cli_error',
            error: err.message
          };
        }
      } else {
        console.log(`[Guild Claude Adapter] Verification FAILED on attempt ${attempts}.`);
        if (attempts >= options.maxAttempts) {
          const elapsed = (Date.now() - startTime) / 60000;
          return {
            success: false,
            attemptsUsed: attempts,
            minutesUsed: elapsed,
            verdict: 'fail',
            failureReason: 'verification_failed',
            error: 'Verification did not pass within allowed attempts'
          };
        }
      }
    }

    const elapsed = (Date.now() - startTime) / 60000;
    return {
      success: false,
      attemptsUsed: attempts,
      minutesUsed: elapsed,
      verdict: 'fail',
      failureReason: 'budget_exhausted',
      error: 'Max execution attempts reached'
    };
  }
}
