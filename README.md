<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="icons/portrove/portrove-white-lockup.svg">
    <img alt="Portrove" src="icons/portrove/portrove-black-lockup.svg" width="265">
  </picture>

  <p><strong>English</strong> · <a href="docs/README.es.md">Español</a></p>

  <p><strong>Know what’s running on localhost. Stop just the server you’re done with.</strong><br>
  A Windows desktop app for managing local projects, ports and services started by you or your AI assistant.</p>

  <p>
    <a href="https://github.com/Dist6/portrove/actions/workflows/windows.yml"><img alt="Windows build" src="https://github.com/Dist6/portrove/actions/workflows/windows.yml/badge.svg?branch=main"></a>
    <img alt="Windows x64" src="https://img.shields.io/badge/Windows-x64-0078D4?style=flat">
    <a href="https://github.com/Dist6/portrove/blob/main/Cargo.toml"><img alt="Rust" src="https://img.shields.io/badge/Rust-343A40?logo=rust&amp;logoColor=white"></a>
    <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/License-MIT-287C56"></a>
  </p>

  <p><a href="#quick-start">Quick start</a> · <a href="#ai-assistants">AI assistants</a> · <a href="CONTRIBUTING.md">Contribute</a> · <a href="https://github.com/Dist6/portrove/issues/new/choose">Open an issue</a></p>

  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/projects-dark.png"><img width="48%" src="docs/screenshots/projects-light.png" alt="Projects shows Atlas Store on port 5173 and Field Notes running UI tests through MCP."></picture>
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/processes-dark.png"><img width="48%" src="docs/screenshots/processes-light.png" alt="Processes shows memory, CPU, time remaining, and separate Keep and Stop controls for Field Notes."></picture>
</div>

## Two servers, both called `node.exe`

You started **Atlas Store** on port 5173. Your assistant started **Field Notes** for a UI test. The test is over, but both servers are still running. Which one can you close?

In the screenshots above, **Field Notes** has an eight-minute timer and the label **MCP · UI tests**. Choose **Stop** on that row and Atlas Store stays online. Choose **Keep** if you still need Field Notes.

These are real Windows screenshots with sample projects. Portrove can stop services it manages. Servers started independently in a terminal are read-only, even when an AI assistant ran the command.

## Quick start

**Windows x64 · Source preview.** Install Git, Rust through rustup and Visual Studio Build Tools with the C++ desktop workload. In PowerShell, run

```powershell
git clone https://github.com/Dist6/portrove.git
cd portrove
rustup toolchain install 1.98.1 --profile minimal
cargo +1.98.1 build --locked --release
.\target\release\portrove.exe
```

### Run your first project

1. Drag a trusted project folder onto **Projects**. Check the suggested start command. Choose **Add only** to save it without running anything.
2. Choose **Add & start**, then **Open** when the server is ready. If startup fails, open **Logs → Diagnose**.
3. Bookmark the address in **Setup → Local address**. With the default supervisor port, an app named `atlas-store` can stay at `http://atlas-store.localhost:47831` even when its server port changes.

Closing the window normally leaves services running in the tray. **Settings → Quit Portrove** stops all managed runs. To keep reminders and error messages silent, turn off **Settings → Monitoring → Notification sounds**.

## What else can I check?

| When you need to… | Open |
| --- | --- |
| Find what’s listening on a port | **Ports** to see the listener and copy its address. **Processes → Find apps** suggests project folders when there’s enough evidence. |
| Start the frontend and API together | **Setup → Linked services** to choose their startup order and reuse services already running. |
| Understand a slow machine | **Processes** for CPU, memory and uptime. **Activity** for run history and logs. |
| Check how a project has changed | **Repository** for local commits and worktrees, **Stack** for dependencies and **Setup** for disk usage. |
| Choose an Android test device | **Android** for emulator profiles, installed apps and free space on connected devices. |

<details>
<summary>See how Portrove checks installed packages</summary>

<p align="center"><img width="440" src="docs/screenshots/versions.png" alt="The installed React version has an update. Portrove could not detect a local Express version."></p>

**Stack → Versions** distinguishes installed versions from declarations. An update check sends recognized package names to the public npm registry. Skip this for private packages. Portrove leaves installation and migration to you.

</details>

## AI assistants

Portrove works on its own. Connect an assistant through the local [Model Context Protocol](https://modelcontextprotocol.io/) server to share the same projects, timers and logs. Only connect clients you trust. They can run saved commands.

In **Settings → MCP**, select **Codex**, choose **Set up Codex** and restart the client. Keep the executable at the same path. Try this in a registered project.

> Use Portrove to check whether this project is already running. Reuse it if it is. Otherwise, start it for the test. When you finish, stop only what you started and tell me what’s still running.

New MCP runs normally expire after 30 minutes or when their connection closes. Finishing a chat turn may leave that connection open. An assistant can stop only runs owned by its connection.

<details>
<summary>Optional Codex plugin and other clients</summary>

For the optional local plugin with the Portrove skill, run this from the repository root with the Codex CLI installed. Choose one setup method to avoid duplicate registrations.

```powershell
.\integrations\install-codex.ps1 -Binary .\target\release\portrove.exe
```

For Claude Code, register the server in the project where you want to use it. Replace the example path with the actual executable path.

```powershell
claude mcp add --scope local --transport stdio portrove -- "C:\Tools\Portrove\portrove.exe" mcp
claude mcp get portrove
```

Claude Code and Antigravity support is experimental.

</details>

## Project guide

<details>
<summary>Ports, services, diagnostics, storage and Android</summary>

- **Processes** groups runs by their timer and age. Age alone cannot establish inactivity. **Find apps** checks local Windows process command lines on demand for recognizable absolute project paths. It returns candidate folders, never raw commands. Verify the folder before adding it. External services are read-only.
- **Project → Logs → Diagnose** summarizes startup problems. **Check** sends a local HTTP HEAD request to the root without following redirects. A response does not prove the whole app works. **Copy for AI** copies a short, predefined diagnostic with port and exit code, excluding raw logs and secrets.
- **Setup → Linked services** links registered projects in launch order. Link dependencies first. Start all reuses compatible running services, starts the main command last and rolls back new launches on a synchronous start failure. It does not wait for database readiness. A later crash is reported separately. Stop group targets the original launch batch. Linked projects retain individual controls. Compose commands are copied for manual use. Docker manages its containers separately.
- **Setup → Local address** gives the alias URL. The supervisor normally listens on port 47831. A fixed app port can be reserved in Edit. Starting Portrove with `dashboard --port 80` uses a portless URL when no supervisor is running and port 80 is available. Optional HTTPS needs an independently configured Caddy instance. The app can copy a loopback Caddyfile snippet. Phone QR previews only appear for a service already listening on all IPv4 interfaces and private local addresses. Use a trusted network. Reachability depends on routing and firewall settings.
- **Stack → Check packages and environment** lists Node dependencies, local versions, keys missing from local dotenv files and common monorepo subfolders. **Stack → Versions → Check for updates** sends recognized Node package names to the public npm registry. Avoid doing this for private package names. No packages are installed or upgraded.
- **Setup → Disk usage** shows logical sizes. Recycle is limited to selected Vite, Next.js and Rust build caches with confirmation. Close external builds first. Recycled files occupy space until removed from the Windows Recycle Bin.
- **Android → Manage** lets you start an emulator separately and select a profile. Testing takes priority among eligible running emulators. Primary is excluded from recommendations and MCP project starts. This does not restrict external ADB tools. Inspect an authorized device for package IDs and free space.
- **Ctrl+K** opens quick search. **Ctrl+N** chooses a project. **/** focuses search. Open **Setup** to manage linked services and local addresses.

</details>

<details>
<summary>Installation, updates and migration</summary>

To create an optional portable ZIP, see [Build and verify](#build-and-verify). After extraction, run `portrove.exe` directly or use `Install.cmd` to add a Start menu entry for the current user. The preview is unsigned.

Background behavior is configurable. Data stays under `%LOCALAPPDATA%\Portrove\data`. To update, quit Portrove, extract a newer package and run its installer. To remove an installation, use `.\Install.ps1 -Uninstall` from the extracted ZIP. User data and plugin settings remain separate.

Quit the previous app and its supervisor first. On first launch Portrove imports projects, preferences, icon choices, Android profiles and activity into a new profile. The original folder stays intact. Logs and live connections are not copied. An explicit `--data-dir` skips import. Remove the old MCP registration in your client, then configure the new executable below.

</details>

## Build and verify

<details>
<summary>Windows tests and local packaging</summary>

Use Windows x64, Visual Studio C++ build tools, Rust, Git, Node and PowerShell 7. Run from the repository root.

```powershell
cargo +1.98.1 test --release --locked
cargo +1.98.1 build --release --locked
pwsh -File tests/smoke.ps1 -CheckExpiry -MockAndroid
pwsh -File tests/slint-desktop.ps1 -FirstRun
pwsh -File tests/slint-desktop.ps1 -CheckPicker -TrayCycles 5
pwsh -File tests/codex-discovery.ps1 -Plugin -Codex (Get-Command codex.exe).Source
pwsh -File packaging/package.ps1
pwsh -File tests/package.ps1 -Zip (Get-Item target/dist/*.zip).FullName
```

The desktop checks require an interactive Windows session. The Codex test requires the native CLI executable. It installs in an isolated profile and does not send a model request. Desktop results in `target/portrove-slint-desktop-check/results.json` include UI and supervisor private bytes in MiB. Development servers are measured separately. The temporary file picker exits after selection or cancellation.

</details>

## Community

Found a problem? [Open an issue](https://github.com/Dist6/portrove/issues/new/choose) in English or Spanish. For code and documentation changes, see [Contributing](CONTRIBUTING.md). Please [report security issues privately](SECURITY.md).

## License and credits

Ripple and Drop are local notification sounds created with ElevenLabs.

Portrove is licensed under the [MIT License](LICENSE). Third-party components retain their own terms. Locally built ZIPs include dependency notices in `THIRD-PARTY.txt`.

<details>
<summary>Third-party software, icons and fonts</summary>

- [Slint](https://slint.dev/) provides the desktop UI.
- [Solar](https://www.figma.com/community/file/1166831539721848736) icons by 480 Design, selected via [Iconify](https://icon-sets.iconify.design/solar/), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Colors and sizes adapted.
- [Geist and Geist Mono](https://github.com/vercel/geist-font), SIL Open Font License 1.1, see ui/fonts/OFL.txt.
- Codex and Claude icons from [LobeHub](https://lobehub.com/icons). Antigravity artwork from [Google](https://antigravity.google/press). Product names and logos belong to their respective owners.
- Android is a trademark of Google LLC. The Android robot is reproduced or modified from work created and shared by Google and used under the [Creative Commons Attribution 3.0 License](https://creativecommons.org/licenses/by/3.0/).

</details>
