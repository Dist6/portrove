# Contributing to Portrove

Portrove helps people run local projects without losing track of servers, ports or emulators. A useful contribution can be a smaller reproduction, a clearer error message or a correction to either language guide.

[Report a bug](https://github.com/Dist6/portrove/issues/new?template=bug.yml) · [Suggest an improvement](https://github.com/Dist6/portrove/issues/new?template=feature.yml) · [Report a vulnerability privately](SECURITY.md)

## Pick one problem

1. Search [open and closed issues](https://github.com/Dist6/portrove/issues?q=is%3Aissue) for the same behavior. Add new evidence to an existing report when possible.
2. For a new feature or a change to saved data, permissions or cleanup behavior, describe the workflow first. Small fixes and documentation edits can go straight to a pull request.
3. Looking for a starting point? Check [good first issues](https://github.com/Dist6/portrove/labels/good%20first%20issue) or try the [first project walkthrough](README.md#run-your-first-project) and tell us where you got stuck.

You can write a report in English or Spanish. Keep application strings in English. Use sample projects and remove identifying information from logs and screenshots.

## Work on a branch

Fork the repository, then clone your fork. Replace `YOUR-USERNAME` with your GitHub username. Run these commands in PowerShell on Windows x64 with Git, Rust (MSVC) and Visual Studio C++ Build Tools.

```powershell
git clone https://github.com/YOUR-USERNAME/portrove.git
cd portrove
git remote add upstream https://github.com/Dist6/portrove.git
git fetch upstream
git switch -c fix/port-conflict upstream/main
rustup toolchain install 1.98.1 --profile minimal --component rustfmt --component clippy
cargo +1.98.1 build --release --locked
.\target\release\portrove.exe dashboard --data-dir "$PWD\target\dev-profile" --port 0
```

The last command uses a separate profile and a free supervisor port. It still runs real commands under your Windows account. Use a disposable project. Quit Portrove from **Settings** when finished.

## Choose your checks

For code changes, start with the following commands. Run the build again after changing Rust or UI code so the desktop tests use your latest executable.

```powershell
cargo +1.98.1 fmt --all -- --check
cargo +1.98.1 clippy --release --locked -- -D warnings
cargo +1.98.1 test --release --locked
cargo +1.98.1 build --release --locked
```

| Change | Additional checks |
| --- | --- |
| Documentation | Preview Markdown in both languages. Check links and image text at narrow widths. |
| Ports, processes or Android | Run `pwsh -File tests/smoke.ps1 -MockAndroid -CheckExpiry` with Node.js installed. Verify external processes survive. Distinguish simulated devices from real ones. |
| Desktop UI | Run `pwsh -File tests/slint-desktop.ps1 -FirstRun` and `pwsh -File tests/slint-desktop.ps1 -CheckPicker -TrayCycles 5`. Leave the test dialogs untouched. Compare compact and expanded layouts and private memory. |
| Codex or MCP | Run `pwsh -File tests/codex-discovery.ps1 -Plugin -Codex (Get-Command codex.exe).Source` with the native CLI. The test uses a separate profile. Note whether you also tested a model session. |
| Packaging | Follow [Build and verify](README.md#build-and-verify) in a clean output directory. Confirm that uninstall preserves user files. |

PowerShell scripts use PowerShell 7. Desktop checks require an interactive Windows session. If a tool or device is unavailable, describe the missing coverage in your PR.

## Submit a pull request

Push your branch to your fork with `git push -u origin HEAD`. Open a pull request against `Dist6/portrove:main`. Use a draft while work is in progress.

- Use a short title describing the result. Link the issue with `Closes #123` only when the change resolves it.
- Explain how to reproduce the problem and how to verify the fix. Include a regression test when practical.
- Keep unrelated refactors, generated builds, profiles and real project data out of the diff.
- For visual changes, include sample screenshots. For process changes, show what stays running and what stops.
- Review generated code yourself. You are responsible for the patch, including any code suggested by an assistant.

Maintainers review the change and the Windows check before merging. Squash merging keeps each change together on `main`. A merge does not publish a release.

## License

Submit work you have the right to share under the project's [MIT license](LICENSE). Identify third-party code, artwork and fonts and include their original licenses and attribution. See [project credits](README.md#license-and-credits).
