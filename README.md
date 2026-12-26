<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="icons/portrove/portrove-white-lockup.svg">
    <img alt="Portrove" src="icons/portrove/portrove-black-lockup.svg" width="265">
  </picture>

  <p><strong>English</strong> · <a href="docs/README.es.md">Español</a></p>

  <h2>What did your AI coding assistant leave running?</h2>
  <p>Portrove is a lightweight Windows app that tracks the servers your assistant starts through it. See which project each server belongs to, check its memory use and stop the ones you’re done with.</p>

  <h3><a href="https://github.com/Dist6/portrove/releases/download/v0.2.0-beta.1/Portrove-0.2.0-beta.1-windows-x64.zip">Download for Windows x64 ↓</a></h3>
  <p>Portrove 0.2.0 Beta 1 · ZIP · 13 MB · <a href="https://github.com/Dist6/portrove/releases/tag/v0.2.0-beta.1">Release notes</a></p>

  <p>
    <a href="https://github.com/Dist6/portrove/actions/workflows/windows.yml"><img alt="Windows build" src="https://github.com/Dist6/portrove/actions/workflows/windows.yml/badge.svg?branch=main"></a>
    <img alt="Windows x64" src="https://img.shields.io/badge/Windows-x64-0078D4?style=flat">
    <a href="https://github.com/Dist6/portrove/blob/main/Cargo.toml"><img alt="Rust" src="https://img.shields.io/badge/Rust-343A40?logo=rust&amp;logoColor=white"></a>
    <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/License-MIT-287C56"></a>
  </p>

  <p><a href="#quick-start">Quick start</a> · <a href="#ai-assistants">AI assistants</a> · <a href="CONTRIBUTING.md">Contribute</a> · <a href="https://github.com/Dist6/portrove/issues/new/choose">Open an issue</a></p>
</div>

You ask Codex to open your online store so you can check a change. Then you test payments and the sales dashboard. You move on to another project. **You only notice the three servers are still running when your PC starts slowing down.** In Windows Task Manager, all three are called `node.exe`. Which ones can you close?

## The same three tests, with and without Portrove

Connect your assistant to Portrove through **MCP**, which lets it check and manage servers from your chat. Ask it to start the tests through Portrove and leave only the store running when it finishes.

![Without Portrove, three node.exe processes remain. With Portrove, the assistant stopped the payment server and sales dashboard. The store is still running on port 5173.](docs/test-run.svg)

*Illustration using sample projects, port and memory values.*

### Ask from the same chat

> Check Portrove for everything that started today. What stopped and what’s still running? Show the port and memory use for each active server.

Open **Activity** to see when each server started and how it finished. Open **Processes** to check what’s still running and stop it yourself.

**If your assistant forgets to clean up**, Portrove stops temporary runs started through MCP after 30 minutes by default, or sooner if the connection closes. The assistant can finish replying while the connection stays open.

## Your projects and servers in Windows

<div align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/projects-dark.png"><img width="48%" src="docs/screenshots/projects-light.png" alt="Two of four saved projects are running. One has a timer."></picture>
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/processes-dark.png"><img width="48%" src="docs/screenshots/processes-light.png" alt="Memory, CPU and time remaining for a test run, with Keep and Stop controls."></picture>
</div>

| If you want to… | Go to… |
| --- | --- |
| Reopen your website without remembering the command or address | **Projects** (left). Choose a project, then **Start** and **Open**. |
| Find out what’s using memory or CPU | **Processes** (right). Check the project name, resource use and time running. |
| Keep testing or finish early | **Keep** cancels the timer. **Stop** ends that run and its child processes. |
| Find out why a port is busy | **Ports** shows the program using it. **Find apps** can suggest its project folder. |

The screenshots use sample projects. You can use Portrove without AI. For servers started outside Portrove, you can inspect the port and process, but Portrove can’t stop them or reliably tell which chat started them.

## Quick start

[Download the Windows x64 ZIP](https://github.com/Dist6/portrove/releases/download/v0.2.0-beta.1/Portrove-0.2.0-beta.1-windows-x64.zip), extract all files and open `portrove.exe`. To add a Start menu shortcut, run `Install.cmd` instead. This beta is unsigned.

<details>
<summary>Optional · Build from source</summary>

To build the Windows app, you’ll need a 64-bit Windows PC, Git, Rust installed through rustup, and Visual Studio Build Tools with **Desktop development with C++**.

Run these commands in a folder where you keep your projects. The first build downloads the dependencies. After that, you can open `target\release\portrove.exe` directly.

```powershell
git clone https://github.com/Dist6/portrove.git
cd portrove
rustup toolchain install 1.98.1 --profile minimal
cargo +1.98.1 build --locked --release
.\target\release\portrove.exe
```

</details>

### Run your first project

1. **Choose a folder.** Drag a project you trust onto **Projects** or click **Add project**. Choose the folder that contains the app’s files.
2. **Review the start command.** This is the instruction you would normally type in a terminal. Portrove suggests one when it recognizes the project. If you’re unsure, choose **Add only**. You can check the project’s instructions and edit the command later in **Setup → Edit project**.
3. **Try it.** Choose **Add & start** or press **Start** on a saved project. If it serves a web page, use **Open** to view it. If startup fails, **Logs → Diagnose** helps you find out why.
4. **Finish on your terms.** Press **Stop** when you’re done. To leave a test running for a little longer, select **Setup → Stop in 30 minutes**.

By default, closing the window leaves Portrove in the Windows tray. **Settings → Quit Portrove** stops all the runs it manages. You can mute reminders and failure alerts in **Settings → Monitoring → Notification sounds**.

## Working on several projects

### Keep the same browser bookmark

A port is the number after `localhost`. Two servers can’t listen on the same address and port at the same time. Use **Ports** to see what’s already there. If an app needs a specific port, set it in **Setup → Edit project**.

For a web app, open **Setup → Local address and HTTPS** and bookmark the address that uses its name. For example, `http://store.localhost:47831` can still point to your store after its underlying port changes. Portrove must be running to route that address.

### Start the parts of an app together

A website may have one program for the pages you see and another for the API that supplies the data. Register both and use **Setup → Linked services** to start them in order. Portrove can reuse a service that’s already running. Starting a database first doesn’t guarantee it’s ready to accept connections.

### Check what changed

| What you want to know | Where to look |
| --- | --- |
| Why did the app stop? | **Activity** shows previous runs and their outcomes. Open **Logs** for the output from a particular run. |
| What does this project use? | **Stack** identifies technologies and shows the package versions it can find locally. |
| How much disk space does it take? | **Setup → Disk usage** measures the project folder. **Processes** shows memory use while it runs. |
| Which version of the code am I testing? | **Repository** shows local Git commits, tags and worktrees. A worktree is another folder where you can work on a different branch of the same repository. |

<details>
<summary>See how Portrove checks installed packages</summary>

<p align="center"><img width="440" src="docs/screenshots/versions.png" alt="The installed React version has an update. Portrove could not detect a local Express version."></p>

**Stack → Versions** distinguishes installed versions from declarations. An update check sends recognized package names to the public npm registry. Skip this for private packages. Portrove leaves installation and migration to you.

</details>

### Choose an Android test device

Open **Android** to see your emulators and connected devices. Inspect an authorized device to check installed apps and free space. Mark an emulator as **Testing** to prefer it for tests, or **Primary** to keep it out of Portrove’s recommendations and assistant launches. This setting only applies inside Portrove.

## AI assistants

**MCP** is the connection that lets your assistant ask Portrove what’s running, read logs and start saved commands. Connect only clients you trust.

1. Keep `portrove.exe` in a stable location. In **Settings → MCP**, select **Codex** and choose **Set up Codex**.
2. Restart Codex. Open a project you’ve already added to Portrove and try this request.

> Use Portrove to check whether this project is running. Reuse it if it is. Otherwise, start it for the test. When you finish, stop only what you started and tell me what’s still running.

Portrove includes setup for Codex. Claude Code and Antigravity support is experimental.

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

Try the same prompt to check that the client can see your projects.

</details>

## More project controls

<details>
<summary>Diagnostics, disk cleanup and local network access</summary>

- **Logs → Diagnose** explains common startup problems. **Copy for AI** copies a short diagnostic without the full logs. An HTTP response confirms that the server answered.
- **Setup → Disk usage** can send selected Vite, Next.js and Rust build caches to the Recycle Bin after confirmation. Close active builds first. Recycled files still use disk space.
- **Setup → Local address and HTTPS** provides a configuration snippet for Caddy. Phone previews require a server listening on all IPv4 interfaces. Only share them on a trusted network.
- **Ctrl+K** opens search. **Ctrl+N** opens the project folder picker.

</details>

<details>
<summary>Installation, updates and migration</summary>

To create an optional portable ZIP, see [Build and verify](#build-and-verify). After extraction, run `portrove.exe` directly or use `Install.cmd` to add a Start menu entry for the current user. The preview is unsigned.

Background behavior is configurable. Data stays under `%LOCALAPPDATA%\Portrove\data`. To update, quit Portrove, extract a newer package and run its installer. To remove an installation, use `.\Install.ps1 -Uninstall` from the extracted ZIP. User data and plugin settings remain separate.

Quit the previous app and its supervisor first. On first launch Portrove imports projects, preferences, icon choices, Android profiles and activity into a new profile. The original folder stays intact. Logs and live connections are not copied. An explicit `--data-dir` skips import. Remove the old MCP registration in your client, then register the new executable in **Settings → MCP**.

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

[Open an issue](https://github.com/Dist6/portrove/issues/new/choose) · [Contribute](CONTRIBUTING.md) · [Report a security issue privately](SECURITY.md)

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
