import { execFileSync } from 'child_process';
import * as path from 'path';

export interface VerifyOptions {
  mode: 'local' | 'sandbox';
  bounty: string;
  base?: string;
  sandboxUser?: string;
  quest?: string;
}

export interface AttestCreateOptions {
  bounty: string;
  verification: string;
  base?: string;
  out: string;
  quest?: string;
  key?: string;
}

export interface PrDryRunOptions {
  bounty: string;
  attestation: string;
  verification?: string;
  outTitle?: string;
  outBody?: string;
  quest?: string;
}

export interface ClaimOptions {
  bounty: string;
}

export interface QuestOptions {
  quest: string;
}

export class Guild {
  private binPath: string;

  constructor(binPath?: string) {
    this.binPath = binPath || path.resolve(__dirname, '../../../target/debug/guild');
  }

  private run(args: string[]): string {
    try {
      const out = execFileSync(this.binPath, args, { stdio: ['pipe', 'pipe', 'inherit'] });
      return out.toString().trim();
    } catch (e: any) {
      if (e.stdout) {
        throw new Error(e.stdout.toString().trim());
      }
      throw new Error(e.message || String(e));
    }
  }

  private runJson(args: string[]): any {
    const fullArgs = ['--format', 'json', ...args];
    const out = this.run(fullArgs);
    try {
      return JSON.parse(out);
    } catch (e) {
      throw new Error(`Failed to parse CLI JSON output: "${out}"`);
    }
  }

  public bounty = {
    validate: (yamlPath: string): boolean => {
      try {
        const parsed = this.runJson(['bounty', 'validate', yamlPath]);
        return parsed.valid === true;
      } catch (e) {
        return false;
      }
    },
    normalize: (yamlPath: string): string => {
      return this.run(['--format', 'json', 'bounty', 'normalize', yamlPath]);
    },
    hash: (yamlPath: string): string => {
      const parsed = this.runJson(['bounty', 'hash', yamlPath]);
      return parsed.hash;
    }
  };

  public verify(options: VerifyOptions): any {
    const args = ['verify'];
    if (options.mode === 'local') {
      args.push('--local');
    } else {
      args.push('--sandbox');
    }
    args.push('--bounty', options.bounty);
    if (options.base) {
      args.push('--base', options.base);
    }
    if (options.sandboxUser) {
      args.push('--sandbox-user', options.sandboxUser);
    }
    if (options.quest) {
      args.push('--quest', options.quest);
    }
    return this.runJson(args);
  }

  public attest = {
    keygen: (outPath: string): void => {
      this.run(['--format', 'json', 'attest', 'keygen', '--out', outPath]);
    },
    create: (options: AttestCreateOptions): any => {
      const args = [
        'attest', 'create',
        '--bounty', options.bounty,
        '--verification', options.verification,
        '--out', options.out
      ];
      if (options.base) args.push('--base', options.base);
      if (options.quest) args.push('--quest', options.quest);
      if (options.key) args.push('--key', options.key);
      return this.runJson(args);
    },
    verify: (attestationPath: string, key?: string, verification?: string, bounty?: string): boolean => {
      const args = ['attest', 'verify', attestationPath];
      if (key) args.push('--key', key);
      if (verification) args.push('--verification', verification);
      if (bounty) args.push('--bounty', bounty);

      try {
        const parsed = this.runJson(args);
        return parsed.verified === true;
      } catch (e) {
        return false;
      }
    }
  };

  public pr = {
    dryRun: (options: PrDryRunOptions): any => {
      const args = [
        'pr',
        '--bounty', options.bounty,
        '--attestation', options.attestation
      ];
      if (options.verification) args.push('--verification', options.verification);
      if (options.outTitle) args.push('--out-title', options.outTitle);
      if (options.outBody) args.push('--out-body', options.outBody);
      if (options.quest) args.push('--quest', options.quest);
      return this.runJson(args);
    }
  };

  public registry = {
    claim: (options: ClaimOptions): any => {
      return this.runJson(['claim', '--bounty', options.bounty]);
    },
    status: (options: QuestOptions): any => {
      return this.runJson(['status', '--quest', options.quest]);
    },
    abandon: (options: QuestOptions): any => {
      return this.runJson(['abandon', '--quest', options.quest]);
    },
    watch: (options: QuestOptions): any => {
      return this.runJson(['watch', '--quest', options.quest]);
    }
  };
}
