# Portrove security policy

**[Report a vulnerability privately](https://github.com/Dist6/portrove/security/advisories/new)**

Use this channel if a project, website or assistant can run an unexpected command, access another project's data, expose credentials or stop a process it does not own. If you are unsure whether a bug is sensitive, report it privately first. For ordinary startup failures, use the [bug form](https://github.com/Dist6/portrove/issues/new/choose).

## What to include

- Windows version, Portrove commit or build, and the affected entry point (desktop, local HTTP, installer or MCP).
- The smallest steps that reproduce the behavior with a disposable project.
- What you expected, what happened and what another user could lose or expose.
- A redacted screenshot or short excerpt if it helps explain the issue.

Replace usernames, private paths, project names and device IDs with examples. Omit tokens, environment files, raw logs and profile files, including `server.json`. If a credential was exposed, revoke or rotate it at its source.

## What happens next

Reports are reviewed privately. The maintainer may request a smaller reproduction, assess affected versions and coordinate a fix and disclosure with the reporter. Please keep reproduction details private during review. There is no guaranteed response time or bounty program.

## Supported code

Source builds and unsigned Windows beta packages share the same security reporting channel. Security fixes target the latest `main` branch. Older commits and personal builds have no separate patch stream. To check which revision you built, run `git rev-parse HEAD` in the repository. There is no official signed binary or automatic update channel.

## Local trust boundaries

| Area | What to watch for |
| --- | --- |
| Project commands | Commands run as your Windows account. Review the command, package scripts and linked services before starting an unfamiliar project. Process grouping helps clean up runs and provides no sandbox. |
| Network | Keep the supervisor on loopback. Never forward its control endpoint through a tunnel or reverse proxy. A service listening on all interfaces may be reachable from other devices. |
| Assistants | Grant MCP access only to clients you trust. They can inspect project details, read logs and launch configured commands. Verify the executable and data directory before granting access. Removing a Codex registration affects future connections. Restart the client and review active runs after disconnecting. |
| Local data | The default profile lives under `%LOCALAPPDATA%\Portrove\data`. Keep it out of Git and public support threads. Logs can contain application secrets. |
| External requests | **Latest** sends the selected name to the public npm registry. **Check for updates** sends all recognized Node package names from the project in batches. Skip these checks for private dependencies. |

Review the [contribution checks](CONTRIBUTING.md#choose-your-checks) before changing process ownership, local routing or assistant permissions.
