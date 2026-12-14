# Portrove

See which projects are running on localhost, open the right one and stop temporary servers left behind by coding agents. Portrove runs on Windows x64 with Rust and Slint.

[Guía en español](docs/README.es.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md)

![Portrove quick panel with six example projects and one running server](docs/quick-panel.png)

## Start here

Portrove currently ships as source only. On Windows x64, install Rust with the MSVC toolchain and Visual Studio C++ build tools. Run these commands from the repository root.

```powershell
rustup toolchain install 1.98.1 --profile minimal
cargo +1.98.1 build --locked --release
.\target\release\portrove.exe
```

To create an optional portable ZIP, see [Build and verify](#build-and-verify). After extraction, run `portrove.exe` directly or use `Install.cmd` to add a Start menu entry for the current user. The preview is unsigned.

Choose a folder. Portrove saves a single known startup suggestion and waits for **Start**. With multiple candidates or no known command, use **Set up**. Review commands before launching trusted code. Adding a folder alone runs no project startup script. The folder icon opens Explorer. The arrow opens the app in a browser. The red square stops a managed run.

Closing the window normally keeps managed runs active in the tray. **Settings → Quit Portrove** stops the supervisor and its managed runs. Background behavior is configurable. Data stays under `%LOCALAPPDATA%\Portrove\data`. To update, quit Portrove, extract a newer package and run its installer. To remove an installation, use `.\Install.ps1 -Uninstall` from the extracted ZIP. User data and plugin settings remain separate.

## Everyday workflows

- **Review** shows temporary runs, runs aged two hours or more, and candidate external listeners. Age is not an idle detector. **Discover** checks local Windows process command lines on demand for recognizable absolute project paths. It returns candidate folders, never raw commands. Verify the folder before adding it. External services are read-only.
- **Project → Tools → Diagnose** summarizes startup problems. **Check** sends a local HTTP HEAD request to the root without following redirects. A response does not prove the whole app works. **Copy for AI** copies a short, predefined diagnostic with port and exit code, excluding raw logs and secrets.
- **Tools → Services** links registered projects in launch order. Link dependencies first. Start all reuses compatible running services, starts the main command last and rolls back new launches on a synchronous start failure. It does not wait for database readiness. A later crash is reported separately. Stop group targets the original launch batch. Linked projects retain individual controls. Compose commands are copied for manual use. Docker manages its containers separately.
- **Tools → Local address** gives the alias URL. The supervisor normally listens on port 47831. A fixed app port can be reserved in Edit. Starting Portrove with `dashboard --port 80` uses a portless URL when no supervisor is running and port 80 is available. Optional HTTPS needs an independently configured Caddy instance. The app can copy a loopback Caddyfile snippet. Phone QR previews only appear for a service already listening on all IPv4 interfaces and private local addresses. Use a trusted network. Reachability depends on routing and firewall settings.
- **Tools → Requirements** lists Node dependencies, local versions, keys missing from local dotenv files and common monorepo subfolders. **Latest** sends the selected package name to the public npm registry. Avoid doing this for private package names. No packages are installed or upgraded.
- **Tools → Storage** shows logical sizes. Recycle is limited to selected Vite, Next.js and Rust build caches with confirmation. Close external builds first. Recycled files occupy space until removed from the Windows Recycle Bin.
- **Workspace → Android → Manage** lets you start an emulator separately and select a profile. Testing takes priority among eligible running emulators. Primary is excluded from recommendations and MCP project starts. This does not restrict external ADB tools. Inspect an authorized device for package IDs and free space.
- **Ctrl+K** opens quick search. **Ctrl+N** chooses a project. **/** focuses search. Use the project menu to find tools on smaller screens.

## Upgrading from the early prototype

Quit the previous app and its supervisor first. On first launch Portrove imports projects, preferences, icon choices, Android profiles and activity into a new profile. The original folder stays intact. Logs and live connections are not copied. An explicit `--data-dir` skips import. Remove the old MCP registration in your client, then configure the new executable below.

## Codex

Choose one integration. To install the local plugin from the extracted ZIP, run the following in PowerShell with Codex CLI installed.

```powershell
.\integrations\install-codex.ps1 -Binary .\portrove.exe
```

Keep the chosen binary at a stable path. If using the installed app, pass `"$env:LOCALAPPDATA\Programs\Portrove\portrove.exe"` instead. Restart the client and ask for `portrove_status`. The local plugin bundles a skill and a stdio MCP configuration. For MCP alone use the setup prompt under **AI assistants**. Claude Code and Antigravity templates are experimental.

New agent runs normally expire after 30 minutes or when their MCP connection closes. Cancelling a chat turn may leave the connection open. Keep running makes an individual run persistent. Agents may only stop runs from their own connection. Never infer ownership from a port number.

## Claude Code

From the repository root after building, register Portrove for this project only. To use it in another project, run the commands there with the absolute path of the executable.

```powershell
claude mcp add --scope local --transport stdio portrove -- (Resolve-Path .\target\release\portrove.exe).Path mcp
claude mcp get portrove
```

The local connection check passed with Claude Code 2.1.79. Agent-driven workflows have not been verified. Remove the registration with `claude mcp remove --scope local portrove`.

## Build and verify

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

## License and credits

Original Portrove code is MIT licensed. Third-party components retain their licenses. See LICENSE and the Windows package's THIRD-PARTY.txt.

- [Slint](https://slint.dev/) provides the desktop UI. See About Portrove in the project list menu.
- [Solar](https://www.figma.com/community/file/1166831539721848736) icons by 480 Design, selected via [Iconify](https://icon-sets.iconify.design/solar/), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Colors and sizes adapted.
- [Geist and Geist Mono](https://github.com/vercel/geist-font), SIL Open Font License 1.1, see ui/fonts/OFL.txt.
- Codex and Claude icons from [LobeHub](https://lobehub.com/icons). Antigravity artwork from [Google](https://antigravity.google/press). Product names and logos belong to their respective owners.
- Android is a trademark of Google LLC. The Android robot is reproduced or modified from work created and shared by Google and used under the [Creative Commons Attribution 3.0 License](https://creativecommons.org/licenses/by/3.0/).
