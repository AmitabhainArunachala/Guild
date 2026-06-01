# AI Adventurer Guild Threat Model (v0.1)

This threat model outlines potential attack vectors, trust boundaries, and mitigation strategies for local and sandbox-based execution of AI bounty verifications.

## 1. Trust Boundaries
- **Untrusted Code**: Any code submitted by an agent or external contributor in a pull request.
- **Trusted CLI**: The `guild` binary running on the host system.
- **Sandbox Environment**: Container sandbox (Docker/Podman) executing the verification command.

## 2. Key Threats & Mitigations

### 2.1 Remote Code Execution on Host
- **Threat**: Untrusted verification commands or malicious dependencies execute code on the host machine.
- **Mitigation**: Sandbox runner must run without privileges (`privileged: false`), with no-network configurations, read-only root directories, and non-root users.

### 2.2 Credential / Secret Exfiltration
- **Threat**: The sandbox container gains access to environment variables, SSH keys, or git credentials and exfiltrates them.
- **Mitigation**: Exclude host secrets from mounting. Enforce `network: none` to block any egress.

### 2.3 Resource Exhaustion (DoS)
- **Threat**: Malicious code causes infinite loops, fork bombs, or high disk usage inside the sandbox.
- **Mitigation**: Enforce CPU, memory, and timeout limits on the container execution.

## 3. Registry & GitHub App Security Guidelines

### 3.1 Docker Daemon Breakouts
> [!CAUTION]
> The sandbox environment MUST NOT mount or expose the host Docker socket (`/var/run/docker.sock`). Exposure of the socket permits absolute breakout privileges, allowing malicious code to control the host system as root.

### 3.2 Proof of Sandbox Execution Only
The hosted registry signature validation ensures that a private key corresponding to a verified operator signed the verification digest. 
- It does **not** protect against malicious operators uploading forged execution reports.
- Maintainers must treat the attestation check purely as cryptographic proof of execution parameters, not as an absolute guarantee of logic correctness.

### 3.3 GitHub Webhook Spoofing
Before releasing the GitHub App, webhooks must be protected using `HMAC-SHA256` signature validation (`X-Hub-Signature-256`) using a shared secret to prevent attackers from sending spoofed events and generating fake comment approvals.

