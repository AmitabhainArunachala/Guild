"use strict";
var __createBinding = (this && this.__createBinding) || (Object.create ? (function(o, m, k, k2) {
    if (k2 === undefined) k2 = k;
    var desc = Object.getOwnPropertyDescriptor(m, k);
    if (!desc || ("get" in desc ? !m.__esModule : desc.writable || desc.configurable)) {
      desc = { enumerable: true, get: function() { return m[k]; } };
    }
    Object.defineProperty(o, k2, desc);
}) : (function(o, m, k, k2) {
    if (k2 === undefined) k2 = k;
    o[k2] = m[k];
}));
var __setModuleDefault = (this && this.__setModuleDefault) || (Object.create ? (function(o, v) {
    Object.defineProperty(o, "default", { enumerable: true, value: v });
}) : function(o, v) {
    o["default"] = v;
});
var __importStar = (this && this.__importStar) || (function () {
    var ownKeys = function(o) {
        ownKeys = Object.getOwnPropertyNames || function (o) {
            var ar = [];
            for (var k in o) if (Object.prototype.hasOwnProperty.call(o, k)) ar[ar.length] = k;
            return ar;
        };
        return ownKeys(o);
    };
    return function (mod) {
        if (mod && mod.__esModule) return mod;
        var result = {};
        if (mod != null) for (var k = ownKeys(mod), i = 0; i < k.length; i++) if (k[i] !== "default") __createBinding(result, mod, k[i]);
        __setModuleDefault(result, mod);
        return result;
    };
})();
Object.defineProperty(exports, "__esModule", { value: true });
exports.Guild = void 0;
const child_process_1 = require("child_process");
const path = __importStar(require("path"));
class Guild {
    binPath;
    constructor(binPath) {
        this.binPath = binPath || path.resolve(__dirname, '../../../target/debug/guild');
    }
    bounty = {
        validate: (yamlPath) => {
            try {
                const out = (0, child_process_1.execSync)(`${this.binPath} --format json bounty validate ${yamlPath}`);
                const parsed = JSON.parse(out.toString().trim());
                return parsed.valid === true;
            }
            catch (e) {
                return false;
            }
        },
        normalize: (yamlPath) => {
            const out = (0, child_process_1.execSync)(`${this.binPath} --format json bounty normalize ${yamlPath}`);
            return out.toString().trim();
        },
        hash: (yamlPath) => {
            const out = (0, child_process_1.execSync)(`${this.binPath} --format json bounty hash ${yamlPath}`);
            const parsed = JSON.parse(out.toString().trim());
            return parsed.hash;
        }
    };
    verify(options) {
        let cmd = `${this.binPath} --format json verify`;
        if (options.mode === 'local') {
            cmd += ' --local';
        }
        else {
            cmd += ' --sandbox';
        }
        cmd += ` --bounty ${options.bounty}`;
        if (options.base) {
            cmd += ` --base ${options.base}`;
        }
        if (options.sandboxUser) {
            cmd += ` --sandbox-user ${options.sandboxUser}`;
        }
        try {
            const out = (0, child_process_1.execSync)(cmd);
            return JSON.parse(out.toString().trim());
        }
        catch (e) {
            if (e.stdout) {
                try {
                    return JSON.parse(e.stdout.toString().trim());
                }
                catch (_) { }
            }
            throw new Error(`Verification run failed: ${e.message || e}`);
        }
    }
    attest = {
        keygen: (outPath) => {
            (0, child_process_1.execSync)(`${this.binPath} --format json attest keygen --out ${outPath}`);
        },
        create: (options) => {
            let cmd = `${this.binPath} --format json attest create --bounty ${options.bounty} --verification ${options.verification} --out ${options.out}`;
            if (options.base)
                cmd += ` --base ${options.base}`;
            if (options.quest)
                cmd += ` --quest ${options.quest}`;
            if (options.key)
                cmd += ` --key ${options.key}`;
            const out = (0, child_process_1.execSync)(cmd);
            return JSON.parse(out.toString().trim());
        },
        verify: (attestationPath, key, verification, bounty) => {
            let cmd = `${this.binPath} --format json attest verify ${attestationPath}`;
            if (key)
                cmd += ` --key ${key}`;
            if (verification)
                cmd += ` --verification ${verification}`;
            if (bounty)
                cmd += ` --bounty ${bounty}`;
            try {
                const out = (0, child_process_1.execSync)(cmd);
                const parsed = JSON.parse(out.toString().trim());
                return parsed.verified === true;
            }
            catch (e) {
                return false;
            }
        }
    };
    pr = {
        dryRun: (options) => {
            let cmd = `${this.binPath} --format json pr --bounty ${options.bounty} --attestation ${options.attestation}`;
            if (options.verification)
                cmd += ` --verification ${options.verification}`;
            if (options.outTitle)
                cmd += ` --out-title ${options.outTitle}`;
            if (options.outBody)
                cmd += ` --out-body ${options.outBody}`;
            const out = (0, child_process_1.execSync)(cmd);
            return JSON.parse(out.toString().trim());
        }
    };
}
exports.Guild = Guild;
