# Contributing to Portrove

Start with the Windows Slint app. See [README](README.md) for the build commands.

## Reproduce the problem

Describe the action you wanted to take, what happened, and the smallest project that reproduces it. Include your Windows version, display scaling and build. For an assistant integration, include the client version and whether the failure happened during discovery, startup or cleanup.

Use a disposable project. Avoid posting real project paths, tokens, logs with secrets, device serials or the contents of your profile.

## Check a change

- For a first-run change, run `pwsh -File tests/slint-desktop.ps1 -FirstRun`. For an existing library, use `-CheckPicker`. Both open a Windows folder dialog. Leave it untouched during the test.
- For lifecycle changes, run `pwsh -File tests/smoke.ps1 -CheckExpiry -MockAndroid`. Check that unrelated processes survive and temporary runs disappear.
- For MCP changes, run `pwsh -File tests/codex-discovery.ps1 -Codex <path-to-codex.exe>`. Add `-Plugin` to test the bundled plugin, import, diagnostics and a complete start/stop cycle with a disposable project. Both modes use isolated profiles. Report actual assistant sessions separately.
- For UI changes, include compact and expanded screenshots using sample data. Compare private memory for the window and supervisor separately from the app being managed.

Keep each pull request focused on one user task. Say which checks passed, what you could not test and whether a change affects existing projects. Keep builds, local profiles and generated test captures out of the patch.
