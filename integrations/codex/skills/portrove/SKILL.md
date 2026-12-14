---
name: portrove
description: Use the Portrove (portrove) MCP server on Windows to inspect, start, reuse and stop local development servers, or select an Android test emulator, when the user asks to use Portrove or test a registered project.
---

Call portrove_status before starting anything. Match the current project by its full folder or worktree path, then use its registered alias. A name or port alone is not sufficient. If the connection is missing, offer Settings → AI assistants → Codex. If the folder is missing, use portrove_import with the absolute folder path only when the user has asked to register it. Otherwise suggest Add project. Do not silently fall back to starting an unmanaged duplicate.

For a local test:

1. Reuse a matching active run when appropriate. Never stop, renew or take ownership of a pre-existing run. If startup is still pending, wait briefly and check status and logs before retrying.
2. Check portrove_requirements for missing keys or package versions without requesting secret values. For an explicitly requested group, inspect the linked commands before calling portrove_services_start. Manage only IDs in started. Never stop reused services. For a new run, check that its configured command and emulator match the requested work. Call portrove_start with the alias and a short task label. Keep its returned ID. If a concurrent start wins, recheck status and treat that run as pre-existing.
3. Check the expected behavior at the returned URL. A listening port alone is not proof. For failures, use portrove_diagnose first, then portrove_logs with the run ID and summarize the relevant error without secrets. Renew only your own temporary runs if the test needs longer.
4. On success, failure or cancellation, call portrove_stop for each ID this session started and verify the result. If the user requests leaving one running, use portrove_keep for that ID instead. Report the URL, what was tested and what remains active. Never kill processes by port.

For Android tests, use portrove_android_inventory and portrove_android_recommend with the required free space. Recheck the chosen serial with portrove_android_device before installation. Use that exact serial. Do not switch to a physical phone on failure.
