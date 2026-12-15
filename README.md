<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="icons/portrove/portrove-white-lockup.svg">
    <img alt="Portrove" src="icons/portrove/portrove-black-lockup.svg" width="265">
  </picture>

  <p><strong>English</strong> · <a href="docs/README.es.md">Español</a></p>

  <p><strong>Your local projects, organized and under control.</strong><br>
  Portrove brings your projects, ports and background processes together in one lightweight Windows app.</p>

  <p>
    <a href="https://github.com/Dist6/portrove/actions/workflows/windows.yml"><img alt="Windows build" src="https://github.com/Dist6/portrove/actions/workflows/windows.yml/badge.svg?branch=main"></a>
    <img alt="Windows x64" src="https://img.shields.io/badge/Windows-x64-0078D4?style=flat">
    <a href="https://github.com/Dist6/portrove/blob/main/Cargo.toml"><img alt="Rust" src="https://img.shields.io/badge/Rust-343A40?logo=rust&amp;logoColor=white"></a>
    <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/License-MIT-287C56"></a>
  </p>

  <p>
    <a href="#quick-start">Quick start</a> ·
    <a href="#ai-assistants">AI assistants</a> ·
    <a href="CONTRIBUTING.md">Contributing</a> ·
    <a href="https://github.com/Dist6/portrove/issues/new/choose">Open an issue</a>
  </p>

  <picture>
    <source media="(max-width: 650px)" srcset="docs/mobile.svg">
    <img src="docs/workflow.svg" width="100%" alt="Ports 5173 and 3000 belong to Atlas. Orbit uses an Android emulator. You can stop the temporary Codex preview on port 4173 and leave the other projects running.">
  </picture>
</div>

## What’s running on my machine?

Three processes in Task Manager can all say `node.exe`. Only one of them is the preview you finished testing. Portrove helps you tell them apart.

| Question | Where to look |
| --- | --- |
| Which project owns this port? | Search by name, alias or port. Reserve a stable address for each project and open it in your browser. |
| What’s using my CPU and memory? | Inspect running processes, resource usage and logs. Review older runs and servers started outside Portrove. |
| What did my AI assistant leave running? | Review temporary runs and choose **Keep running** or **Stop**. A temporary run normally expires after 30 minutes or when its MCP connection closes. |
| Which services belong together? | Link a frontend, API and other services, choose their startup order and control each one separately. |
| Which Android emulator should I use? | Inspect devices, installed packages and free space. Mark a test emulator and keep your primary device out of agent recommendations. |

The illustration uses example projects and resource values. Portrove can stop the runs it manages. External processes are read-only.

<details>
<summary>See the desktop panel with six example projects</summary>

<p align="center">
  <img src="docs/quick-panel.png" width="450" alt="Portrove showing six projects, one running server and its memory and CPU usage">
</p>

</details>

## Quick start

Portrove is available as source code. You’ll need Windows x64, Git, Rust with the MSVC toolchain and Visual Studio C++ Build Tools. Run these commands in PowerShell.

```powershell
git clone https://github.com/Dist6/portrove.git
cd portrove
rustup toolchain install 1.98.1 --profile minimal
cargo +1.98.1 build --locked --release
.\target\release\portrove.exe
```

### Run your first project

1. Press **Ctrl+N** and choose a trusted folder. Adding a folder doesn’t run any scripts.
2. Review the suggested command in **Edit**. If Portrove finds several options or none, choose **Set up** to select or enter a command.
3. Select **Start**, then use the arrow to open the app in your browser. If startup fails, open **Tools → Diagnose**.
4. Use the red square to stop the server. Closing the window normally keeps services running in the tray. **Settings → Quit Portrove** stops all managed runs.

Press **Ctrl+K** to switch projects. Open **Workspace** for ports, processes, Android devices and run history.

## AI assistants

Portrove exposes a local [Model Context Protocol (MCP)](https://modelcontextprotocol.io/) server. The desktop panel and your assistant share the same list of running projects.

### Codex

With the Codex CLI installed, run this from the repository root after building Portrove.

```powershell
.\integrations\install-codex.ps1 -Binary .\target\release\portrove.exe
```

For an extracted portable ZIP, use `.\portrove.exe` instead. Keep the chosen binary at a stable path. If using the installed app, pass `"$env:LOCALAPPDATA\Programs\Portrove\portrove.exe"` instead. Restart the client and ask for `portrove_status`. The local plugin bundles a skill and a stdio MCP configuration. For MCP alone use the setup prompt under **AI assistants**. Claude Code and Antigravity templates are experimental.

New agent runs normally expire after 30 minutes or when their MCP connection closes. Cancelling a chat turn may leave the connection open. Keep running makes an individual run persistent. Agents may only stop runs from their own connection. Never infer ownership from a port number.

### Claude Code

From the repository root after building, register Portrove for this project only. To use it in another project, run the commands there with the absolute path of the executable.

```powershell
claude mcp add --scope local --transport stdio portrove -- (Resolve-Path .\target\release\portrove.exe).Path mcp
claude mcp get portrove
```

The local connection check passed with Claude Code 2.1.79. Agent-driven workflows have not been verified. Remove the registration with `claude mcp remove --scope local portrove`.

## Project guide

<details>
<summary>Ports, services, diagnostics, storage and Android</summary>

- **Review** shows temporary runs, runs aged two hours or more, and candidate external listeners. Age is not an idle detector. **Discover** checks local Windows process command lines on demand for recognizable absolute project paths. It returns candidate folders, never raw commands. Verify the folder before adding it. External services are read-only.
- **Project → Tools → Diagnose** summarizes startup problems. **Check** sends a local HTTP HEAD request to the root without following redirects. A response does not prove the whole app works. **Copy for AI** copies a short, predefined diagnostic with port and exit code, excluding raw logs and secrets.
- **Tools → Services** links registered projects in launch order. Link dependencies first. Start all reuses compatible running services, starts the main command last and rolls back new launches on a synchronous start failure. It does not wait for database readiness. A later crash is reported separately. Stop group targets the original launch batch. Linked projects retain individual controls. Compose commands are copied for manual use. Docker manages its containers separately.
- **Tools → Local address** gives the alias URL. The supervisor normally listens on port 47831. A fixed app port can be reserved in Edit. Starting Portrove with `dashboard --port 80` uses a portless URL when no supervisor is running and port 80 is available. Optional HTTPS needs an independently configured Caddy instance. The app can copy a loopback Caddyfile snippet. Phone QR previews only appear for a service already listening on all IPv4 interfaces and private local addresses. Use a trusted network. Reachability depends on routing and firewall settings.
- **Tools → Requirements** lists Node dependencies, local versions, keys missing from local dotenv files and common monorepo subfolders. **Latest** sends the selected package name to the public npm registry. Avoid doing this for private package names. No packages are installed or upgraded.
- **Tools → Storage** shows logical sizes. Recycle is limited to selected Vite, Next.js and Rust build caches with confirmation. Close external builds first. Recycled files occupy space until removed from the Windows Recycle Bin.
- **Workspace → Android → Manage** lets you start an emulator separately and select a profile. Testing takes priority among eligible running emulators. Primary is excluded from recommendations and MCP project starts. This does not restrict external ADB tools. Inspect an authorized device for package IDs and free space.
- **Ctrl+K** opens quick search. **Ctrl+N** chooses a project. **/** focuses search. Use the project menu to find tools on smaller screens.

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

| I want to… | Where to start |
| --- | --- |
| Report a bug or suggest a feature | [Open an issue](https://github.com/Dist6/portrove/issues/new/choose) in English or Spanish. |
| Improve Portrove | Read the [contributing guide](CONTRIBUTING.md) and work on a branch. |
| Report a vulnerability | Follow the [security policy](SECURITY.md) and send a private report. |

## License and credits

Portrove is licensed under the [MIT License](LICENSE). Third-party components retain their own terms. Locally built ZIPs include dependency notices in `THIRD-PARTY.txt`.

<details>
<summary>Third-party software, icons and fonts</summary>

- [Slint](https://slint.dev/) provides the desktop UI. See About Portrove in the project list menu.
- [Solar](https://www.figma.com/community/file/1166831539721848736) icons by 480 Design, selected via [Iconify](https://icon-sets.iconify.design/solar/), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Colors and sizes adapted.
- [Geist and Geist Mono](https://github.com/vercel/geist-font), SIL Open Font License 1.1, see ui/fonts/OFL.txt.
- Codex and Claude icons from [LobeHub](https://lobehub.com/icons). Antigravity artwork from [Google](https://antigravity.google/press). Product names and logos belong to their respective owners.
- Android is a trademark of Google LLC. The Android robot is reproduced or modified from work created and shared by Google and used under the [Creative Commons Attribution 3.0 License](https://creativecommons.org/licenses/by/3.0/).

</details>
