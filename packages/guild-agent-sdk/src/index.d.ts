export interface VerifyOptions {
    mode: 'local' | 'sandbox';
    bounty: string;
    base?: string;
    sandboxUser?: string;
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
}
export declare class Guild {
    private binPath;
    constructor(binPath?: string);
    bounty: {
        validate: (yamlPath: string) => boolean;
        normalize: (yamlPath: string) => string;
        hash: (yamlPath: string) => string;
    };
    verify(options: VerifyOptions): any;
    attest: {
        keygen: (outPath: string) => void;
        create: (options: AttestCreateOptions) => any;
        verify: (attestationPath: string, key?: string, verification?: string, bounty?: string) => boolean;
    };
    pr: {
        dryRun: (options: PrDryRunOptions) => any;
    };
}
