"use strict";

const $ = (id) => document.getElementById(id);
const main = $("main");
const sections = { inventory: "Projects", ports: "TCP ports", processes: "Processes", android: "Android", activity: "Activity", settings: "Settings" };
const stackGroups = { frontend: "Frontend", backend: "Backend", databases: "Database / storage", runtime: "Runtimes", tooling: "Tooling" };
const refreshRates = { 1000: "Every second", 2500: "Every 2.5 seconds", 5000: "Every 5 seconds", 10000: "Every 10 seconds" };
const defaults = {
  startup: "inventory", restore: false, refresh: 2500, compact: false, confirmStop: false,
  allPorts: localStorage.getItem("portrove-all-ports") === "true", showWindows: false, androidSpace: 512,
};
const workspacePreferences = loadWorkspacePreferences();
const pins = new Set((localStorage.getItem("portrove-pinned-projects") || "").split(",").filter(Boolean));
const iconKey = "portrove-project-icons";
const projectIcons = readProjectIcons();
const automaticIcons = new Map();
document.body.classList.toggle("compact", workspacePreferences.compact);

function readProjectIcons() {
  try { return new Map(Object.entries(JSON.parse(localStorage.getItem(iconKey) || "{}"))); }
  catch { return new Map(); }
}

function loadWorkspacePreferences() {
  try { return { ...defaults, ...JSON.parse(localStorage.getItem("portrove-workspace-settings") || "{}") }; }
  catch { return { ...defaults }; }
}

function saveWorkspacePreference(key, value) {
  workspacePreferences[key] = value;
  localStorage.setItem("portrove-workspace-settings", JSON.stringify(workspacePreferences));
}

function startingPage() {
  const selected = workspacePreferences.restore ? localStorage.getItem("portrove-last-section") : workspacePreferences.startup;
  return Object.hasOwn(sections, selected) ? selected : "inventory";
}

const view = {
  data: { projects: [], runs: [], ports: [], last_runs: [] },
  details: new Map(),
  history: new Map(),
  disk: new Map(),
  logs: new Map(),
  page: startingPage(),
  alias: null,
  tab: "summary",
  android: null,
  androidError: "",
  preferences: null,
  portsReady: false,
  allPorts: workspacePreferences.allPorts,
  osProcesses: null,
  showProcesses: workspacePreferences.showWindows,
  portQuery: "",
  projectQuery: "",
  activeOnly: false,
  projectSort: "registered",
  processQuery: "",
  historyQuery: "",
  historyReport: null,
  androidRecommendation: null,
  token: null,
  ready: false,
  rendered: null,
};
const bootDeadline = performance.now() + 5500;
function finishStartup() {
  if ($("startup").hidden) return;
  $("startup").hidden = true;
  for (const region of document.querySelectorAll(".topbar, .workspace")) region.inert = false;
}

function el(tag, style, ...children) {
  const node = document.createElement(tag);
  if (style) node.className = style;
  for (const child of children.flat()) {
    if (child != null && child !== false) node.append(child instanceof Node ? child : String(child));
  }
  return node;
}

function solar(name) {
  const namespace = "http://www.w3.org/2000/svg";
  const icon = document.createElementNS(namespace, "svg");
  const use = document.createElementNS(namespace, "use");
  icon.setAttribute("class", "glyph");
  icon.setAttribute("aria-hidden", "true");
  icon.setAttribute("focusable", "false");
  use.setAttribute("href", "/solar.svg#" + name);
  icon.append(use);
  return icon;
}

function automaticallyDetectedIcon(path) {
  if (!automaticIcons.has(path)) {
    automaticIcons.set(path, api("/api/project-icon", "POST", { path }).catch(() => {
      automaticIcons.delete(path);
      return null;
    }));
  }
  return automaticIcons.get(path);
}

function projectMark(project, option = projectIcons.get(project.alias), onResult) {
  const words = (project.name || "").trim().match(/[\p{L}\p{N}]+/gu) || [];
  const initials = words.length > 1 ? [...words[0]][0] + [...words[1]][0] : [...(words[0] || "")].slice(0, 2).join("");
  const fallback = initials ? el("span", "", initials.toUpperCase()) : solar("folder");
  const mark = el("span", "project-mark", fallback);
  mark.setAttribute("aria-hidden", "true");
  const useImage = (value) => {
    const image = el("img");
    image.alt = "";
    image.decoding = "async";
    image.addEventListener("load", () => {
      mark.replaceChildren(image);
      mark.classList.add("has-image");
      onResult?.(value);
    }, { once: true });
    image.addEventListener("error", () => onResult?.(null), { once: true });
    image.src = value.data_url;
  };
  if (typeof option === "string") useImage({ data_url: option });
  else if (option !== null && project.path) {
    automaticallyDetectedIcon(project.path).then(value => {
      if (value?.data_url) useImage(value);
      else onResult?.(null);
    });
  }
  return mark;
}

function button(label, style, action, disabled = false, icon) {
  const node = el("button", style, icon && solar(icon), label && el("span", "", label));
  node.type = "button";
  node.disabled = disabled;
  node.addEventListener("click", async () => {
    try {
      const result = action();
      if (result && typeof result.then === "function") {
        node.disabled = true;
        node.setAttribute("aria-busy", "true");
        await result;
      }
    } catch (error) {
      notice(error.message);
    } finally {
      node.disabled = disabled;
      node.removeAttribute("aria-busy");
    }
  });
  return node;
}

function current() {
  return view.data.projects.find((project) => project.alias === view.alias);
}

function runFor(alias) {
  return view.data.runs.find((run) => run.alias === alias);
}

function latestRun(alias) {
  return view.data.last_runs?.find(run => run.alias === alias);
}

function projectLogId(alias) {
  return runFor(alias)?.id || latestRun(alias)?.id || view.history.get(alias);
}

let noticeTimer;
function notice(message) {
  $("notice").textContent = message;
  $("notice").hidden = false;
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => { $("notice").hidden = true; }, 5200);
}

async function copyText(text, message) {
  await navigator.clipboard.writeText(text);
  notice(message);
}

function confirmAction(title, description, label) {
  const dialog = $("confirm-dialog");
  $("confirm-title").textContent = title;
  $("confirm-description").textContent = description;
  $("confirm-accept").textContent = label;
  dialog.returnValue = "";
  return new Promise((resolve) => {
    dialog.addEventListener("close", () => resolve(dialog.returnValue === "accept"), { once: true });
    dialog.showModal();
  });
}

async function api(path, method = "GET", body) {
  const response = await fetch(path, {
    method,
    headers: {
      ...(view.token ? { Authorization: "Bearer " + view.token } : {}),
      ...(body ? { "Content-Type": "application/json" } : {}),
    },
    body: body ? JSON.stringify(body) : undefined,
  });
  const data = await response.json();
  if (!response.ok) throw new Error(data.error || "Portrove did not respond.");
  return data;
}

let refreshing;
async function refresh(force = false) {
  if (refreshing) {
    if (!force) return;
    await refreshing;
  }
  const task = updateStatus(force);
  refreshing = task;
  try {
    await task;
  } finally {
    if (refreshing === task) refreshing = null;
  }
}

async function updateStatus(force) {
  try {
    if (!view.token) view.token = (await api("/api/token")).token;
    const data = await api(view.page === "ports" ? "/api/status" : "/api/overview");
    if (Array.isArray(data.ports)) view.portsReady = true;
    view.data = { ports: view.data.ports, ...data };
    updateHeaderActivity(data.runs);
    for (const run of view.data.runs) view.history.set(run.alias, run.id);
    if (!current()) view.alias = view.data.projects[0]?.alias ?? null;
    const first = !view.ready;
    view.ready = true;
    finishStartup();
    $("offline").hidden = true;
    $("older-supervisor").hidden = Array.isArray(data.last_runs);
    const canRender = !main.querySelector(".action-menu[open]") &&
      !document.activeElement?.matches("main :focus-visible, .sidebar :focus-visible");
    if (force || (canRender && view.rendered !== structure())) {
      render();
      const project = current();
      if (showsProject() && project && !view.details.has(project.alias)) await loadDetails(project.alias);
    } else {
      updateRunValues();
    }
    if (first) loadSection(view.page);
    if (view.page === "projects" && view.tab === "logs") void loadLogs(projectLogId(view.alias));
  } catch (error) {
    view.token = null;
    updateHeaderActivity(null);
    $("offline").hidden = !view.ready;
    if (!view.ready && performance.now() >= bootDeadline) {
      finishStartup();
      main.replaceChildren(header("Portrove is offline"), el("p", "error", error.message));
    }
  }
}

function loadSection(page) {
  if (page === "android" && !view.android) void loadAndroid();
  if (page === "settings") void readPreferences();
  if (page === "activity") void readActivity();
  if (page === "processes" && view.showProcesses && !view.osProcesses) void readWindowsProcesses();
}

function structure() {
  const { projects, runs, ports, dashboard_port, last_runs } = view.data;
  return JSON.stringify([
    view.page, view.alias, view.tab, dashboard_port, projects, last_runs,
    runs.map(({ age, expires_in, cpu, ram, ...rest }) => rest),
    view.page === "ports" ? [view.portsReady, ports] : null,
  ]);
}

const runFormats = {
  age: (run) => duration(run.age),
  cpu: (run) => sizeFormat.format(run.cpu) + "%",
  ram: (run) => bytes(run.ram),
  expiry: (run) => run.temporary ? "Expires in " + duration(run.expires_in) : "Until stopped",
};

function runValue(run, field) {
  if (!run) return "—";
  const node = el("span", "", runFormats[field](run));
  node.dataset.runId = run.id;
  node.dataset.runField = field;
  return node;
}

function updateRunValues() {
  const runs = new Map(view.data.runs.map((run) => [run.id, run]));
  for (const node of main.querySelectorAll("[data-run-field]")) {
    const run = runs.get(node.dataset.runId);
    const text = run ? runFormats[node.dataset.runField](run) : "—";
    if (node.textContent !== text) node.textContent = text;
  }
}

function updateHeaderActivity(runs) {
  const count = runs?.length;
  const control = $("workspace-activity");
  const cpu = runs?.reduce((total, run) => total + (Number(run.cpu) || 0), 0);
  const ram = runs?.reduce((total, run) => total + (Number(run.ram) || 0), 0);
  $("active-count").textContent = count == null ? "Workspace offline" : count + " running";
  $("active-cpu").textContent = cpu == null ? "—" : sizeFormat.format(Math.min(100, cpu)) + "%";
  $("active-ram").textContent = ram == null ? "—" : bytes(ram);
  control.classList.toggle("is-running", Boolean(count));
  control.setAttribute("aria-label", count == null ? "Open Processes. Workspace offline." :
    ["Open Processes.", count + " Portrove runs.", "CPU " + $("active-cpu").textContent + ".", "RAM " + $("active-ram").textContent + "."].join(" "));
}

async function loadDetails(alias, force = false) {
  if (view.details.has(alias) && !force) return;
  view.details.set(alias, null);
  try {
    const details = await api("/api/details/" + alias);
    const project = view.data.projects.find(project => project.alias === alias);
    if (!details.stack && project) {
      try { details.stack = (await api("/api/project-preview", "POST", { path: project.path })).stack; }
      catch { /* Other project details remain available. */ }
    }
    view.details.set(alias, details);
  } catch (error) {
    view.details.set(alias, { error: error.message });
  }
  if (view.alias === alias && showsProject()) render();
}

function showsProject() {
  return view.page === "projects";
}

function showProject(alias) {
  view.alias = alias;
  view.page = "projects";
  view.tab = "summary";
  render();
  if (alias) return loadDetails(alias);
}

const sizeFormat = new Intl.NumberFormat("en", { maximumFractionDigits: 1 });
function bytes(value) {
  if (value < 1024) return value + " B";
  if (value < 1024 ** 2) return sizeFormat.format(value / 1024) + " KiB";
  if (value < 1024 ** 3) return sizeFormat.format(value / 1024 ** 2) + " MiB";
  return sizeFormat.format(value / 1024 ** 3) + " GiB";
}

function duration(seconds) {
  if (seconds < 60) return seconds + " s";
  if (seconds < 3600) return Math.floor(seconds / 60) + " min";
  return Math.floor(seconds / 3600) + " h " + Math.floor(seconds % 3600 / 60) + " min";
}

function table(columns, rows, empty, { style = "", selected = -1 } = {}) {
  if (!rows.length) return el("p", "muted", empty);
  return el("div", "table-scroll", el("table", style,
    el("thead", "", el("tr", "", columns.map((name) => {
      const header = el("th", "", name);
      header.scope = "col";
      return header;
    }))),
    el("tbody", "", rows.map((row, index) =>
      el("tr", index === selected ? "selected-row" : "", row.map((value) => el("td", "", value ?? "—"))))),
  ));
}

function card(title, content, action, icon) {
  const heading = el("h2", "section-title", icon && solar(icon), title);
  return el("section", "card", el("div", "section-head", heading, action), el("div", "section-body", content));
}

function facts(rows) {
  return el("dl", "facts", rows.map(([label, value]) =>
    el("div", "", el("dt", "", label), el("dd", "", value))));
}

function metric(label, value, icon) {
  return el("div", "metric", el("dt", "", solar(icon), label), el("dd", "", value));
}

function header(title, subtitle, { actions = [], icon, mark, status } = {}) {
  const path = subtitle && el("span", "path", subtitle);
  if (path) path.title = subtitle;
  return el("div", "headerline",
    el("div", "heading-group", mark, icon && el("span", "heading-icon", solar(icon)),
      el("div", "heading-text", el("div", "heading-row", el("h1", "", title), status), path)),
    actions.length > 0 && el("div", "actions", actions));
}

function localLink(url, label, style, icon) {
  const link = el("a", style, icon && solar(icon), label);
  link.href = url;
  link.target = "_blank";
  link.rel = "noopener noreferrer";
  return link;
}

function renderSidebar() {
  const projects = $("projects");
  projects.parentElement.hidden = view.page !== "projects";
  if (!projects.parentElement.hidden) projects.replaceChildren(...view.data.projects.map((project) => {
    const active = view.page === "projects" && view.alias === project.alias;
    const node = button(project.name, "project-button" + (active ? " active" : ""), () => showProject(project.alias));
    node.replaceChildren(projectMark(project), el("span", "project-name", project.name));
    if (runFor(project.alias)) {
      const indicator = el("span", "dot project-indicator");
      indicator.title = "Running";
      node.append(indicator);
    }
    node.setAttribute("aria-current", active ? "page" : "false");
    node.title = project.path;
    return node;
  }));
  for (const node of document.querySelectorAll("[data-page]")) {
    const currentPage = node.dataset.page === view.page;
    node.classList.toggle("active", currentPage || (view.page === "projects" && node.dataset.page === "inventory"));
    node.setAttribute("aria-current", currentPage ? "page" : "false");
  }
}

async function runAction(path, body) {
  let result;
  try { result = await api(path, "POST", body); }
  catch (error) { await refresh(true); throw error; }
  if (result.alias && result.id) view.history.set(result.alias, result.id);
  await refresh(true);
  view.historyReport = null;
  if (view.page === "activity") await readActivity();
}

async function stopRun(run) {
  if (workspacePreferences.confirmStop && !await confirmAction("Stop this run?", "Portrove will stop its processes and any emulator started for this run.", "Stop run")) return;
  return runAction("/api/runs/stop", { id: run.id });
}

function endpointRow(project, run) {
  const endpoint = project.alias + ".localhost:" + view.data.dashboard_port;
  const url = run?.url || "http://" + endpoint;
  return el("section", "endpoint-card",
    el("div", "endpoint-info", solar("link"),
      el("div", "endpoint-text", el("span", "endpoint-label", "Local address"),
        el("code", "endpoint-url", run?.url ? localLink(url, endpoint) : endpoint))),
    el("div", "actions",
      button("Copy URL", "button quiet", () => copyText(url, "URL copied."), false, "copy"),
      run?.url && localLink(url, "Open", "button secondary", "arrow-right-up")));
}

function statusPill(run, project) {
  const past = latestRun(project.alias);
  const failed = run?.exit_code || (!run && past?.outcome === "Failed");
  const waiting = run && (run.awaiting_port ?? (run.requested_port && !run.port && run.age < 12));
  const ready = run && (!run.requested_port || run.port);
  return el("span", "status-pill" + (failed ? " failed" : ready ? " running" : run ? " starting" : ""),
    el("span", "dot"), failed ? "Run failed" : ready ? "Running" : waiting ? "Starting" : run ? "No local port" :
      past?.outcome === "Exited" ? "Exited" : project.command || project.avd ? "Stopped" : "Inspect only");
}

function runControl(project, run, compact = false) {
  const command = project.command || project.avd;
  if (!command && !run && compact) return null;
  const label = run ? "Stop" : command ? "Start" : "Configure startup";
  const style = compact ? "button icon quiet tile-run" : "button" + (run ? " secondary" : command ? " primary" : "");
  const action = run ? () => stopRun(run) : command ? () => runAction("/api/runs", { alias: project.alias }) : () => openForm(project, "run");
  const control = button(compact ? "" : label, style + (run ? " danger" : ""), action, false,
    run ? "stop" : command ? "play" : "programming");
  if (compact) {
    control.title = label + " " + project.name;
    control.setAttribute("aria-label", control.title);
  }
  return control;
}

function gitSummary(details, compact = false) {
  const repo = details?.repository;
  return repo ? facts([
    ["Branch", el("code", "", repo.branch || "Detached HEAD")],
    ...(compact ? [] : [["HEAD", el("code", "", repo.head?.slice(0, 10) || "No commits")]]),
    ["Worktrees", String(repo.worktrees.length)],
  ]) : el("p", "muted section-message", details ? "No Git repository found." : "Reading repository…");
}

function runNotice(project, run) {
  const past = latestRun(project.alias);
  let summary;
  let detail;
  let failed = false;
  if (run?.exit_code || (!run && past?.outcome === "Failed")) {
    const code = run?.exit_code ?? past?.exit_code;
    failed = true;
    summary = "The run failed";
    detail = code == null ? "Open the logs to see what prevented it from starting." : `A managed process exited with code ${code}. Open the logs for its output.`;
  } else if (run?.requested_port && !run.port) {
    const waiting = run.awaiting_port ?? run.age < 12;
    const emulatorPort = Number(run.emulator?.split("-").at(-1));
    const ports = [...new Set(run.ports || [])].filter(port => port !== emulatorPort && port !== emulatorPort + 1);
    summary = waiting ? "Waiting for a local server" : "Processes are running. No app URL is available.";
    detail = waiting ? `Watching TCP port ${run.requested_port}.` : ports.length ?
      `Listening ports: ${ports.join(", ")}. Set the app port in project settings if you expect an HTTP server.` :
      "The command has not opened a local TCP port. Workers and scripts can run without one.";
  } else if (!run && past?.outcome === "Exited") {
    summary = "The command exited";
    detail = past.exit_code == null ? "Its processes have ended." : `Exit code ${past.exit_code}.`;
  } else {
    return null;
  }
  return el("section", `run-notice${failed ? " failed" : ""}`, el("div", "", el("strong", "", summary), el("p", "", detail)),
    projectLogId(project.alias) && button("View logs", "button small", () => {
      view.alias = project.alias;
      view.page = "projects";
      return showTab("logs", project);
    }, false, "document-text"));
}

function stackSummary(stack) {
  if (!stack) return el("p", "muted", "Reading project manifests…");
  return facts(Object.entries(stackGroups).map(([key, label]) => {
    const known = new Map();
    for (const tech of stack[key] || []) {
      if (!known.get(tech.name)?.version) known.set(tech.name, tech);
    }
    const entries = [...known.values()];
    if (!entries.length) return [label, el("span", "muted", "Not detected")];
    const shown = entries.slice(0, 3).map(tech => el("span", "stack-tech",
      tech.name, tech.version && el("code", "stack-version", tech.version)));
    if (entries.length > shown.length) shown.push(el("span", "muted", "+" + (entries.length - shown.length)));
    return [label, el("span", "stack-tech-list", shown)];
  }));
}

function summary(project, run, details) {
  const disk = view.disk.get(project.alias);
  const activeRows = run ? [
    ["Source", run.origin],
    ["Lifetime", runValue(run, "expiry")],
    ["Processes", run.pids.join(", ")],
    ["TCP ports", [...new Set(run.ports)].join(", ") || "Detecting"],
    ...(run.emulator ? [["Emulator", run.emulator]] : []),
  ] : [];
  return el("div", "stack",
    runNotice(project, run),
    endpointRow(project, run),
    el("section", "workbench",
      el("div", "workbench-main",
        card("Runtime", el("div", "",
          el("dl", "metrics",
            metric("Uptime", runValue(run, "age"), "clock-circle"),
            metric("App port", run ? (run.port ?? run.requested_port ?? "—") : project.port ?? "Automatic", "server-2"),
            metric("CPU", runValue(run, "cpu"), "cpu"),
            metric("RAM", runValue(run, "ram"), "monitor")),
          run ? facts(activeRows) : el("p", "muted section-message", "This project is stopped."),
        ), run?.temporary && button("Keep running", "button small", () => runAction("/api/runs/keep", { id: run.id }), false, "bookmark"), "play"),
        card("Environment", facts([
        ["Command", project.command ? el("code", "", project.command) : "Not configured"],
        ["Configured AVD", project.avd || "—"],
        ["Disk usage", disk ? bytes(disk.bytes) + " · " + disk.files.toLocaleString("en") + " files" +
          (disk.skipped ? " · " + disk.skipped + " skipped" : "") : "Not measured"],
      ]), button("Measure disk usage", "button small quiet", async () => {
        notice("Measuring folder size…");
        view.disk.set(project.alias, await api("/api/disk/" + project.alias));
        render();
      }, false, "database"), "programming")),
      el("aside", "workbench-side",
        card("Project stack", stackSummary(details?.stack),
          button("View stack", "button small quiet", () => showTab("versions", project), false, "alt-arrow-right"), "box"),
        card("Local Git", gitSummary(details),
          button("View repository", "button small quiet", () => showTab("repo", project), false, "alt-arrow-right"), "branching-paths-up"))),
  );
}

function repository(details) {
  if (!details) return loading("Reading Git history and worktrees…");
  if (!details.repository) return card("Local repository",
    el("p", "muted", details.error || details.git_message || "This folder does not contain a Git repository."),
    null, "branching-paths-up");
  const repo = details.repository;
  return el("div", "stack",
    card("Local repository", el("div", "repo-paths",
      el("span", "", "Root ", el("code", "", repo.root)),
      el("span", "", "Git ", el("code", "", repo.git_dir)),
      el("span", "", "Branch ", el("code", "", repo.branch || "Detached HEAD")),
      el("span", "", "HEAD ", el("code", "", repo.head || "No commits")),
    ), null, "branching-paths-up"),
    card("Worktrees", table(["Folder", "Branch", "HEAD", "Status"], repo.worktrees.map((w) => [
      el("code", "", w.path), w.branch || "Detached HEAD", el("code", "", w.head?.slice(0, 10) || "—"),
      [w.locked && "Locked", w.prunable && "Folder missing"].filter(Boolean).join(" · ") || "Available",
    ]), "No worktrees found."), null, "folder-with-files"),
    card("Local commits", table(["Commit", "Message", "Author", "Date"], repo.commits.map((commit) => {
      const hash = el("code", "", commit.short_hash);
      hash.title = commit.hash;
      return [hash, commit.subject, commit.author, new Date(commit.date).toLocaleString("en")];
    }), "No local commits yet."), null, "history"),
    card("Git tags", table(["Tag", "Reference", "Date"], repo.tags.map((tag) => [
      tag.name, el("code", "", tag.target), tag.date && new Date(tag.date).toLocaleDateString("en"),
    ]), "This repository has no tags yet."), null, "bookmark"),
  );
}

function versions(details) {
  if (!details) return loading("Reading stack versions…");
  if (details.error) return el("p", "error", details.error);
  const detected = Object.entries(stackGroups).flatMap(([key, label]) => (details.stack?.[key] || []).map(tech => [
    label, tech.name, tech.version ? el("code", "", tech.version) : "—", el("code", "", tech.source),
  ]));
  return el("div", "stack",
    card("Detected stack", table(["Layer", "Technology", "Declared version", "Source"], detected,
      "No recognized frameworks or data services were found in this project's manifests."), null, "programming"),
    card("Project metadata and installed tools", table(["Component", "Version", "Source"], details.versions.map((v) => [
      v.name, el("code", "", v.version), v.source,
    ]), "No versions found in this folder."), null, "box"),
    card("Services and databases", el("div", "stack",
      details.compose.files.length ? el("p", "muted", details.compose.files.join(", ")) : null,
      details.compose.services.length > 0 && details.compose.message && el("p", "muted", details.compose.message),
      table(["Service", "Image", "Type"], details.compose.services.map((s) => [
        s.name, s.image ? el("code", "", s.image) : "—", s.database ? "Database / cache" : "Service",
      ]), details.compose.message || "No Docker Compose services found."),
    ), null, "database"),
  );
}

const ansiControl = /\x1b(?:\][^\x07\x1b]*(?:\x07|\x1b\\)|\[[0-?]*[ -/]*[@-~]|[PX^_][\s\S]*?\x1b\\|[ -/]*[@-_])/g;
const stripControls = text => text.replace(/[\x00-\x08\x0b-\x1f\x7f]/g, "");
const normalizeLog = text => text.replace(/\r\n?/g, "\n");
const plainLog = text => stripControls(normalizeLog(text).replace(ansiControl, ""));
const lastTerminalText = new WeakMap();

function terminalOutput(node, text) {
  if (lastTerminalText.get(node) === text) return;
  lastTerminalText.set(node, text);
  const atEnd = node.scrollHeight - node.clientHeight - node.scrollTop < 18;
  const position = node.scrollTop;
  const fragment = document.createDocumentFragment();
  let color = "";
  let bold = false;
  for (const [index, line] of normalizeLog(text).split("\n").entries()) {
    if (index) fragment.append("\n");
    const plain = plainLog(line);
    const error = /\b(?:error(?:\[\w+\])?|exception|failed|fatal|panic(?:ked)?|command not found|not recognized as an internal)\b|^npm ERR!|^Traceback\b/i.test(plain);
    const warning = /\b(?:warn(?:ing)?|starting|waiting)\b/i.test(plain);
    const success = /\b(?:ready|listening|compiled successfully|started server|running at)\b/i.test(plain);
    const info = /\binfo\b|^\s*(?:GET|POST|PUT|PATCH|DELETE)\s+\//i.test(plain);
    const level = error ? "terminal-error" : warning ? "terminal-warning" : success ? "terminal-success" : info ? "terminal-info" : "";
    function append(segment) {
      if (!segment) return;
      const style = [color || level, bold && "terminal-bold"].filter(Boolean).join(" ");
      const content = stripControls(segment);
      fragment.append(style ? el("span", style, content) : content);
    }
    let start = 0;
    for (const match of line.matchAll(ansiControl)) {
      append(line.slice(start, match.index));
      start = match.index + match[0].length;
      const sgr = /^\x1b\[([\d;]*)m$/.exec(match[0]);
      if (!sgr) continue;
      const codes = sgr[1].split(";").map(Number);
      for (let i = 0; i < codes.length; i++) {
        const code = codes[i];
        if (code === 0) { color = ""; bold = false; }
        else if (code === 1 || code === 22) bold = code === 1;
        else if (code === 39) color = "";
        else if (code >= 30 && code <= 37) color = "ansi-" + (code - 30);
        else if (code >= 90 && code <= 97) color = "ansi-" + (code - 82);
        else if (code === 38 || code === 48 || code === 58) {
          const mode = codes[++i];
          i += mode === 5 ? 1 : mode === 2 ? 3 : 0;
        }
      }
    }
    append(line.slice(start));
  }
  node.replaceChildren(fragment);
  node.scrollTop = atEnd ? node.scrollHeight : position;
}

const pendingLogs = new Map();
function loadLogs(id) {
  if (!id) return;
  if (pendingLogs.has(id)) return pendingLogs.get(id);
  const load = api("/api/logs/" + id).then(result => {
    view.logs.set(id, { text: result.text || "" });
  }).catch(error => {
    view.logs.set(id, { text: view.logs.get(id)?.text || "", error: error.message });
  }).finally(() => {
    pendingLogs.delete(id);
    const output = $("project-run-log");
    if (output?.dataset.runId === id) syncProjectLog(output, $("project-copy-log"));
  });
  pendingLogs.set(id, load);
  return load;
}

function syncProjectLog(output, copy) {
  const result = view.logs.get(output.dataset.runId);
  terminalOutput(output, result?.text || result?.error || (result ? "No output yet." : "Reading run output…"));
  output.title = result?.error || "";
  copy.disabled = !result?.text;
}

function runLogs(logId, run) {
  const suffix = run ? "Live output" : "Last run";
  if (!logId) return card("Run logs", el("p", "muted", "Start the project to capture its output."), null, "document-text");
  const output = el("pre", "terminal");
  output.id = "project-run-log";
  output.dataset.runId = logId;
  output.tabIndex = 0;
  output.setAttribute("aria-label", "Run output");
  const copy = button("Copy logs", "button small", () => copyText(plainLog(view.logs.get(logId)?.text || ""), "Run logs copied."), false, "copy");
  copy.id = "project-copy-log";
  syncProjectLog(output, copy);
  return el("section", "run-log-panel",
    el("div", "section-head", el("div", "log-heading", el("h2", "section-title", "Run logs"), el("span", "log-state", suffix)),
      el("div", "actions", button("Refresh", "button small quiet", () => loadLogs(logId), false, "restart"), copy)),
    output);
}

function projectMenu(project, run) {
  const summary = el("summary", "button icon quiet project-menu-toggle", solar("menu-dots"));
  summary.setAttribute("aria-label", "More project actions");
  summary.title = "More project actions";
  const menu = el("details", "action-menu", summary,
    el("div", "menu-content", button(pins.has(project.alias) ? "Unpin project" : "Pin project", "button quiet", () => {
      if (pins.has(project.alias)) pins.delete(project.alias);
      else pins.add(project.alias);
      savePins();
      render();
      main.querySelector(".project-menu-toggle")?.focus({ preventScroll: true });
    }, false, "bookmark"), window.portroveDesktop && button("Open folder", "button quiet", async () => {
      menu.open = false;
      summary.focus();
      await api("/api/desktop/open-folder", "POST", { path: project.path });
    }, false, "folder"), button("Remove project", "button quiet danger", async () => {
      menu.open = false;
      summary.focus();
      if (!await confirmAction("Remove " + project.name + " from Portrove",
        "Portrove will remove this project from the list and keep its files on disk.", "Remove")) return;
      await api("/api/projects/" + project.alias, "DELETE");
      pins.delete(project.alias);
      savePins();
      saveIconPreference(project.alias, undefined);
      view.details.delete(project.alias);
      await refresh(true);
    }, Boolean(run), "trash-bin-trash")));
  return menu;
}

function showTab(tab, project) {
  view.tab = tab;
  render();
  return tab === "logs" ? loadLogs(projectLogId(project.alias)) : loadDetails(project.alias);
}

function projectView(project) {
  const run = runFor(project.alias);
  const actions = [
    button("Edit", "button quiet", () => openForm(project), Boolean(run), "pen-2"),
    projectMenu(project, run),
    runControl(project, run),
  ];
  const logId = projectLogId(project.alias);
  const tabs = [["summary", "Overview", "widget-2"], ["repo", "Repository", "branching-paths-up"],
    ["versions", "Stack", "box"], ["logs", "Logs", "document-text"]];
  const tabbar = el("nav", "tabs", tabs.map(([key, title, icon]) => {
    const tab = button(title, "tab" + (key === view.tab ? " active" : ""), () => {
      const focused = document.activeElement === tab;
      const loading = showTab(key, project);
      if (focused) main.querySelector(".tab.active")?.focus();
      return loading;
    }, false, icon);
    tab.setAttribute("aria-current", key === view.tab ? "page" : "false");
    return tab;
  }));
  tabbar.setAttribute("aria-label", "Project details");
  const details = view.details.get(project.alias);
  let content;
  switch (view.tab) {
    case "repo": content = repository(details); break;
    case "versions": content = versions(details); break;
    case "logs": content = runLogs(logId, run); break;
    default: content = summary(project, run, details);
  }
  if (view.tab === "repo" || view.tab === "versions") {
    tabbar.append(button("Refresh data", "button small quiet", () => loadDetails(project.alias, true), false, "restart"));
  }
  main.replaceChildren(header(project.name, project.path, {
    actions, mark: projectMark(project), status: statusPill(run, project),
  }), tabbar, content);
}

function projectEmpty() {
  return el("section", "card empty",
    solar("folder-with-files"),
    el("h2", "", "Add a local project"),
    el("p", "", "Choose a folder to inspect its repository or set up a startup command."),
  );
}

function searchField(placeholder, value, onInput) {
  const input = el("input");
  input.type = "search";
  input.value = value;
  input.placeholder = placeholder;
  input.setAttribute("aria-label", placeholder);
  input.addEventListener("input", () => onInput(input.value));
  return el("label", "filter", solar("magnifer"), input);
}

function savePins() { localStorage.setItem("portrove-pinned-projects", [...pins].join(",")); }

function projectTile(project) {
  const run = runFor(project.alias);
  const select = button(project.name, "inventory-project", () => showProject(project.alias));
  select.title = "Open " + project.name;
  select.replaceChildren(projectMark(project), el("span", "inventory-project-text",
    el("strong", "", project.name), el("code", "", project.alias + ".localhost")));
  if (pins.has(project.alias)) {
    const pin = el("span", "tile-pin", solar("bookmark"));
    pin.title = "Pinned project";
    select.append(pin);
  }
  const port = run?.port ?? project.port;
  const meta = el("div", "tile-meta", statusPill(run, project),
    port && el("code", "tile-port", String(port)));
  return el("article", "project-tile", select,
    el("div", "tile-footer", meta, runControl(project, run, true)));
}

function inventoryView() {
  const count = view.data.projects.length;
  const action = button("Add project", "button primary", () => openForm(), false, "add-circle");
  action.id = "add";
  const title = header("Projects", count ? count + (count === 1 ? " project" : " projects") : null, { actions: [action] });
  if (!count) return main.replaceChildren(title, projectEmpty());
  const results = el("div", "inventory-results");
  function updateProjects() {
    const query = view.projectQuery.trim().toLowerCase();
    const shown = view.data.projects.filter((project) =>
      (!view.activeOnly || runFor(project.alias)) &&
      [project.name, project.alias, project.path].some((value) => value.toLowerCase().includes(query)));
    shown.sort((a, b) => Number(pins.has(b.alias)) - Number(pins.has(a.alias))
      || (view.projectSort === "running" ? Number(Boolean(runFor(b.alias))) - Number(Boolean(runFor(a.alias))) : 0)
      || (view.projectSort === "registered" ? 0 : a.name.localeCompare(b.name)));
    results.replaceChildren(shown.length ? el("div", "project-grid", shown.map(projectTile)) :
      el("p", "muted inventory-empty", "No projects match this filter."));
  }
  const filter = searchField("Search projects…", view.projectQuery, (value) => {
    view.projectQuery = value;
    updateProjects();
  });
  const running = button("Running only", "button secondary" + (view.activeOnly ? " selected" : ""), () => {
    view.activeOnly = !view.activeOnly;
    running.classList.toggle("selected", view.activeOnly);
    running.setAttribute("aria-pressed", String(view.activeOnly));
    updateProjects();
  });
  running.setAttribute("aria-pressed", String(view.activeOnly));
  const sort = settingSelect("Sort", view.projectSort, { registered: "Project order", name: "Name", running: "Running first" }, value => {
    view.projectSort = value;
    updateProjects();
  });
  sort.classList.add("inventory-sort");
  updateProjects();
  main.replaceChildren(title, el("section", "inventory-board",
    el("div", "inventory-toolbar", filter, el("div", "actions", sort, running)), results));
}

function render() {
  view.rendered = structure();
  renderSidebar();
  if (view.page === "inventory") return inventoryView();
  if (view.page === "ports") return portsView();
  if (view.page === "android") return androidView();
  if (view.page === "processes") return processesView();
  if (view.page === "settings") return settingsView();
  if (view.page === "activity") return activityView();
  const project = current();
  if (project) return projectView(project);
  return inventoryView();
}

const typicalAppPort = (port) => (port >= 3000 && port <= 3010) || (port >= 5173 && port <= 5183)
  || [4000, 4200, 4321, 5000, 5001, 5500, 5555, 6006, 8000, 8001, 8080, 8081, 8443, 8888, 9000, 9229].includes(port);
function developmentPort(row) {
  if (row.managed || view.data.projects.some(project => project.port === row.port)) return true;
  const name = (row.name || "").toLowerCase();
  if (["system", "svchost.exe", "lsass.exe", "spoolsv.exe", "services.exe", "portrove.exe"].includes(name)) return false;
  return typicalAppPort(row.port);
}

function loading(text) {
  return el("div", "loading-state", el("p", "muted", text), el("progress"));
}

function switchControl(text, checked, change) {
  const input = el("input");
  input.type = "checkbox";
  input.checked = checked;
  input.setAttribute("role", "switch");
  input.addEventListener("change", () => change(input.checked, input));
  return el("label", "switch-control", input, el("span", "switch-track"), el("span", "", text));
}

function portsView() {
  const results = el("div");
  function updatePorts() {
    if (!view.portsReady) return results.replaceChildren(loading("Discovering listening ports…"));
    const query = view.portQuery.trim().toLowerCase();
    const matches = view.data.ports.filter(p => view.allPorts || developmentPort(p)).filter((p) => [p.port, p.ip, p.pid, p.name, p.managed ? "Portrove" : "External"]
      .some((value) => String(value ?? "").toLowerCase().includes(query)));
    results.replaceChildren(table(["Port", "Address", "Process", "PID", "Source", ""], matches.map((p) => [
      el("code", "", p.port), el("code", "", p.ip), p.name || "—", p.pid, p.managed ? "Portrove" : "External",
      button("Copy endpoint", "button small quiet", () => copyText(tcpEndpoint(p), "Endpoint copied."), false, "copy"),
    ]), query ? "No results match your search." : view.allPorts ? "No listening ports found." : "No development ports found. Turn on Show all ports to see other listeners."));
  }
  updatePorts();
  const controls = el("div", "page-controls", searchField("Search port, PID or process", view.portQuery, (value) => {
      view.portQuery = value;
      updatePorts();
    }), switchControl("Show all ports", view.allPorts, checked => {
      view.allPorts = checked;
      saveWorkspacePreference("allPorts", checked);
      updatePorts();
    }));
  main.replaceChildren(header("TCP ports", "Listening TCP sockets on this PC"), controls, results);
}

function tcpEndpoint(listener) {
  const ip = listener.ip === "0.0.0.0" ? "127.0.0.1" : listener.ip === "::" ? "::1" : listener.ip;
  return `${ip.includes(":") ? `[${ip}]` : ip}:${listener.port}`;
}

async function readActivity() {
  try { view.historyReport = await api("/api/activity"); }
  catch (error) { view.historyReport = { error: error.message }; }
  if (view.page === "activity") render();
}

let historyLogSequence = 0;
async function openHistoryLog(run) {
  const sequence = ++historyLogSequence;
  const log = $("history-log");
  $("history-title").textContent = `${run.project} logs`;
  terminalOutput(log, "Reading run output…");
  log.title = "";
  $("copy-history-log").disabled = true;
  $("copy-history-log").querySelector("span").textContent = "Copy logs";
  $("history-dialog").showModal();
  try {
    const result = await api("/api/logs/" + run.id);
    if (sequence !== historyLogSequence) return;
    terminalOutput(log, result.text || "No output was captured.");
    $("copy-history-log").disabled = !result.text;
  } catch (error) {
    if (sequence === historyLogSequence) terminalOutput(log, error.message);
  }
}

$("copy-history-log").addEventListener("click", async () => {
  const button = $("copy-history-log");
  try {
    await navigator.clipboard.writeText($("history-log").textContent);
    button.querySelector("span").textContent = "Copied";
  } catch (error) { $("history-log").title = error.message; }
});

function activityView() {
  const report = view.historyReport;
  const actions = [button("Refresh", "button quiet", readActivity, false, "restart")];
  if (report?.runs?.length) actions.push(button("Copy history", "button", () => copyText(JSON.stringify(report.runs, null, 2), "Run history copied."), false, "copy"));
  const title = header("Activity", "Recent runs started by you or an agent", { actions });
  if (!report) return main.replaceChildren(title, loading("Reading run history…"));
  if (report.error) return main.replaceChildren(title, el("p", "error", report.error));
  const results = el("div");
  function update() {
    const query = view.historyQuery.trim().toLowerCase();
    const shown = report.runs.filter(run => [run.project, run.source, run.alias, run.outcome, run.port]
      .some(value => String(value ?? "").toLowerCase().includes(query)));
    results.replaceChildren(table(["Project", "Started", "Outcome", "Source", "Port", "Actions"], shown.map(run => {
      const project = view.data.projects.find(value => value.alias === run.alias);
      const canRunAgain = project && (project.command || project.avd) && !runFor(run.alias);
      const outcome = el("span", run.outcome === "Failed" ? "run-outcome failed" : "run-outcome", run.outcome,
        run.exit_code == null ? null : el("code", "exit-code", `Exit ${run.exit_code}`));
      return [run.project, new Date(run.started).toLocaleString(), outcome, run.source, run.port ?? "—", el("div", "actions",
        button("Log", "button small", () => openHistoryLog(run), false, "document-text"),
        canRunAgain && button("Run again", "button small quiet", () => runAction("/api/runs", { alias: run.alias })))];
    }), query ? "No runs match your search." : "Run a project to start collecting history."));
  }
  const search = searchField("Search runs", view.historyQuery, value => { view.historyQuery = value; update(); });
  update();
  main.replaceChildren(title,
    !report.available && el("p", "page-note", "This supervisor predates run history. Quit Portrove when your runs are finished, then open this version to start recording."),
    report.storage_error && el("p", "error page-note", `Run history could not be stored. ${report.storage_error}`),
    report.runs.length > 0 && el("div", "page-controls", search), results);
}

async function readWindowsProcesses() {
  view.osProcesses = null;
  render();
  try { view.osProcesses = await api("/api/processes"); }
  catch (error) { view.osProcesses = { error: error.message }; }
  if (view.page === "processes") render();
}

function processesView() {
  const controls = switchControl("Show Windows processes", view.showProcesses, checked => {
    view.showProcesses = checked;
    if (checked && !view.osProcesses) void readWindowsProcesses();
    else render();
  });
  const managedByPid = new Set(view.data.runs.flatMap(run => run.pids));
  const started = el("div");
  const windows = view.showProcesses ? el("div") : null;
  function updateRows() {
    const query = view.processQuery.trim().toLowerCase();
    const matches = (...values) => values.some(value => String(value ?? "").toLowerCase().includes(query));
    const runs = view.data.runs.filter(run => matches(run.alias, run.origin, ...run.pids,
      view.data.projects.find(project => project.alias === run.alias)?.name));
    started.replaceChildren(table(["Project", "Source", "PIDs", "CPU", "Memory", "Uptime", ""], runs.map(run => {
    const project = view.data.projects.find(item => item.alias === run.alias);
    return [button(project?.name || run.alias, "button quiet", () => showProject(run.alias)), run.origin,
      el("code", "", run.pids.join(", ")), runValue(run, "cpu"), runValue(run, "ram"), runValue(run, "age"),
      button("Stop", "button danger", () => stopRun(run))];
    }), query ? "No managed runs match your search." : "No Portrove runs are active."));
    if (windows) {
      const rows = view.osProcesses;
      windows.replaceChildren(!rows ? loading("Reading Windows processes…") : rows.error ? el("p", "error", rows.error)
        : table(["Process", "PID", "Parent PID", "Memory", "Source"], rows.filter(row => matches(row.name, row.pid, row.parent_pid))
          .sort((a, b) => b.ram - a.ram).map(row => [row.name, row.pid, row.parent_pid, row.ram ? bytes(row.ram) : "—",
            managedByPid.has(row.pid) ? "Portrove" : "Windows / external"]), "No matching processes found."));
    }
  }
  updateRows();
  const search = searchField("Search process, project or PID", view.processQuery, value => { view.processQuery = value; updateRows(); });
  const stop = view.data.runs.length > 1 && button("Stop all managed runs", "button danger", stopAllRuns);
  main.replaceChildren(header("Processes", null, { actions: stop ? [stop] : [] }), el("div", "page-controls", search, controls), el("div", "stack",
    card("Managed runs", started), windows && card("Windows process snapshot", windows, button("Refresh", "button small", readWindowsProcesses))));
}

async function stopAllRuns() {
  const runs = view.data.runs.slice();
  if (!await confirmAction("Stop all managed runs?", `Portrove will stop ${runs.length} runs and any emulators it started for them.`, "Stop all")) return;
  const results = await Promise.allSettled(runs.map(run => api("/api/runs/stop", "POST", { id: run.id })));
  view.historyReport = null;
  await refresh(true);
  const failures = results.filter(result => result.status === "rejected").length;
  notice(failures ? `${failures} runs could not be stopped. Check the process list.` : "All managed runs stopped.");
}

async function readPreferences() {
  if (!window.portroveDesktop) return;
  try { view.preferences = await api("/api/desktop/preferences"); }
  catch (error) { view.preferences = { error: error.message }; }
  if (view.page === "settings") render();
}

function settingsView() {
  let behavior;
  if (!window.portroveDesktop) behavior = el("p", "muted", "Open the Portrove desktop app to change window behavior.");
  else if (!view.preferences) behavior = loading("Reading preferences…");
  else if (view.preferences.error) behavior = el("p", "error", view.preferences.error);
  else {
    async function changePreference(key, checked, control) {
      control.disabled = true;
      try { view.preferences = await api("/api/desktop/preferences", "PUT", { [key]: checked }); }
      catch (error) { control.checked = !checked; notice(error.message); }
      finally { control.disabled = false; }
      releaseInput.disabled = view.preferences.quit_on_close;
    }
    const release = switchControl("Release window memory in the tray", view.preferences.release_window_on_close,
      (checked, control) => changePreference("release_window_on_close", checked, control));
    const releaseInput = release.querySelector("input");
    releaseInput.disabled = view.preferences.quit_on_close;
    const quit = switchControl("Quit when the window closes", view.preferences.quit_on_close,
      (checked, control) => changePreference("quit_on_close", checked, control));
    behavior = el("div", "settings-list",
      el("div", "settings-option", quit,
        el("p", "muted", "Turning this on stops Portrove and its managed runs when you close the window.")),
      el("div", "settings-option", release,
        el("p", "muted", "Closing frees the window’s memory and keeps your runs active. Reopening loads a fresh view.")));
  }
  const startupViews = Object.fromEntries(Object.entries(sections).filter(([key]) => key !== "settings"));
  const changeToggle = (text, key, note, apply = () => {}) => el("div", "settings-option",
    switchControl(text, workspacePreferences[key], checked => { saveWorkspacePreference(key, checked); apply(checked); }),
    note && el("p", "muted", note));
  const workspace = el("div", "settings-list",
    settingSelect("Startup section", workspacePreferences.startup, startupViews, value => saveWorkspacePreference("startup", value)),
    changeToggle("Restore the last section", "restore", "Overrides the startup section."),
    changeToggle("Compact tables", "compact", "Fits more rows on screen.", checked => document.body.classList.toggle("compact", checked)));
  const monitoring = el("div", "settings-list",
    settingSelect("Live refresh", workspacePreferences.refresh, refreshRates, value => { saveWorkspacePreference("refresh", Number(value)); schedulePoll(); }),
    changeToggle("Show all TCP ports", "allPorts", null, checked => { view.allPorts = checked; }),
    changeToggle("Show Windows processes by default", "showWindows", "Includes processes outside Portrove.", checked => { view.showProcesses = checked; }),
    changeToggle("Confirm before stopping a run", "confirmStop"));
  const android = settingSelect("Minimum free space for an emulator recommendation", workspacePreferences.androidSpace,
    { 256: "256 MiB", 512: "512 MiB", 1024: "1 GiB", 2048: "2 GiB", 4096: "4 GiB" }, value => saveWorkspacePreference("androidSpace", Number(value)));
  const shortcuts = facts([["Quick switch", el("kbd", "", "Ctrl+K")], ["Add project", el("kbd", "", "Ctrl+N")], ["Find in the current view", el("kbd", "", "/")]]);
  const dataPath = view.data.data_dir;
  const connect = button("Connect client", "button small", openIntegrations, false, "plug-circle");
  connect.id = "connect";
  main.replaceChildren(header("Settings"), el("div", "settings-grid",
    card("Integrations", el("p", "muted", "Connect Codex, Antigravity, Claude Code or another local MCP client."), connect, "plug-circle"),
    card("Window behavior", behavior), card("Workspace", workspace), card("Monitoring", monitoring),
    card("Android", android), card("Keyboard shortcuts", shortcuts),
    window.portroveDesktop && dataPath && card("Local data", el("code", "settings-path", dataPath),
      button("Open folder", "button small", () => api("/api/desktop/open-folder", "POST", { path: dataPath }), false, "folder"))));
}

function settingSelect(text, current, choices, action) {
  const select = el("select");
  for (const [value, label] of Object.entries(choices)) {
    const option = el("option", "", label);
    option.value = value;
    select.append(option);
  }
  select.value = String(current);
  select.addEventListener("change", () => action(select.value));
  return el("label", "setting-select", el("span", "", text), select);
}

async function loadAndroid() {
  view.android = null;
  view.androidError = "";
  if (view.page === "android") render();
  try {
    view.android = await api("/api/android/workspace");
    $("avds").replaceChildren(...view.android.avds.map(({ name }) => {
      const option = el("option");
      option.value = name;
      return option;
    }));
  } catch (error) { view.androidError = error.message; }
  if (view.page === "android") render();
}

let deviceCheck = 0;
async function inspectAndroid(serial) {
  const sequence = ++deviceCheck;
  view.androidSelection = { serial, pending: true };
  render();
  let result;
  try { result = await api("/api/android/device", "POST", { serial }); }
  catch (error) { result = { serial, error: error.message }; }
  if (sequence !== deviceCheck) return;
  view.androidSelection = result;
  if (view.page === "android") render();
}

function inspectedDevice(android) {
  const device = view.androidSelection;
  if (!device) return null;
  const packages = device.packages?.map(name => [el("code", "", name),
    android.application_ids.filter(project => project.package === name).map(project => project.name).join(", ") || "—"]);
  const body = device.pending ? loading("Reading device storage and packages…") : device.error ? el("p", "error", device.error) : el("div", "stack",
    facts([["Serial", el("code", "", device.serial)], ["Free space on /data", device.free_bytes == null ? "Unavailable" : bytes(device.free_bytes)]]),
    packages ? table(["Installed app package", "Matched project"], packages, "No third-party apps found.") : el("p", "muted", "Package inventory is unavailable."));
  return card("Device details", body, button("Close", "button small quiet", () => { deviceCheck++; view.androidSelection = null; render(); }));
}

function androidView() {
  const android = view.android;
  const title = header("Android", "Local emulators and devices visible to ADB", {
    actions: [button("Refresh", "button quiet", loadAndroid, false, "restart"),
      button("Recommend emulator", "button", recommendEmulator, !view.android || Boolean(view.androidRecommendation?.pending))],
  });
  if (!android) return main.replaceChildren(title, view.androidError ? el("p", "error", view.androidError) : loading("Discovering Android devices…"));
  const deviceRows = android.devices.map(device => [device.model || (device.emulator ? "Android emulator" : "Android device"),
    el("code", "", device.serial), device.emulator ? "Emulator" : "Physical", device.status === "device" ? "Online" : device.status,
    device.project || "—", button("Inspect", "button small", () => inspectAndroid(device.serial), device.status !== "device")]);
  const avdRows = android.avds.map(avd => [avd.name, avd.ram_mib ? bytes(avd.ram_mib * 1024 ** 2) : "—", avd.disk_bytes == null ? avd.disk || "—" : bytes(avd.disk_bytes),
    avd.projects.map(project => project.name).join(", ") || "—",
    el("div", "avd-location", pathPreview(avd.path), window.portroveDesktop && el("div", "actions",
      button("Open folder", "button small", () => api("/api/desktop/open-folder", "POST", { path: avd.path })),
      avd.config_available && button("Open config.ini", "button small quiet", () => api("/api/desktop/open-avd-config", "POST", { path: avd.path }))))]);
  main.replaceChildren(title, el("div", "stack",
    android.notice && el("p", "muted", android.notice),
    emulatorRecommendation(),
    card("Connected devices", table(["Device", "Serial", "Type", "ADB status", "Managed project", ""], deviceRows, "No online devices or emulators are visible to ADB.")),
    inspectedDevice(android),
    card("Configured virtual devices", table(["AVD", "RAM", "Data partition", "Configured projects", "Location"], avdRows, "No AVD configurations found.", { style: "avd-table" }))));
}

function pathPreview(path) {
  const segments = path.split(/[\\/]/).filter(Boolean);
  const preview = segments.length <= 2 ? path : `${/^[a-z]:/i.test(path) ? segments[0] + "\\" : ""}…\\${segments.at(-1)}`;
  const code = el("code", "avd-path", preview);
  code.title = path;
  return code;
}

async function recommendEmulator() {
  view.androidRecommendation = { pending: true };
  render();
  try { view.androidRecommendation = await api("/api/android/recommend", "POST", { min_free_mib: workspacePreferences.androidSpace }); }
  catch (error) { view.androidRecommendation = { error: error.message }; }
  if (view.page === "android") render();
}

function emulatorRecommendation() {
  const report = view.androidRecommendation;
  if (!report) return null;
  const device = report.recommended;
  const details = report.pending ? loading("Checking free space on running emulators…")
    : report.error ? el("p", "error", report.error)
      : !device ? el("p", "muted", `No authorized running emulator has ${report.minimum_free_mib} MiB of measured free space.`)
        : facts([["Serial", el("code", "", device.serial)], ["Free space", bytes(device.free_bytes)],
          ["Installed apps", device.packages == null ? "Unavailable" : String(device.packages.length)]]);
  return card("Emulator recommendation", details,
    device && button("Inspect", "button small", () => inspectAndroid(device.serial)));
}

const projectForm = $("project-form");
const projectDialog = $("project-dialog");
const projectFields = projectForm.elements;
let folderCheck = 0;
let folderCheckTimer;
let draftIcon;
let iconSelection = 0;
const iconSource = $("project-icon-source");

function saveIconPreference(alias, value, previousAlias = alias) {
  const next = new Map(projectIcons);
  next.delete(previousAlias);
  if (value === undefined) next.delete(alias);
  else next.set(alias, value);
  try {
    localStorage.setItem(iconKey, JSON.stringify(Object.fromEntries(next)));
    projectIcons.clear();
    for (const [key, entry] of next) projectIcons.set(key, entry);
  } catch {
    notice("The project was saved. This device could not save its icon preference.");
  }
}

function updateIconPreview() {
  const wrapper = $("project-icon-preview");
  const note = $("project-icon-note");
  const source = iconSource.value;
  const path = projectFields.namedItem("path").value.trim();
  const name = projectFields.namedItem("name").value || path.split(/[\\/]/).filter(Boolean).at(-1) || "";
  const option = source === "auto" ? undefined : source === "custom" ? draftIcon ?? null : null;
  $("project-icon-mode").textContent = source === "custom" ? "Custom" : source === "initials" ? "Initials" : "Automatic";
  $("choose-project-icon").hidden = source !== "custom";
  note.textContent = source === "initials" || (source === "custom" && !draftIcon) ? "" :
    source === "custom" ? "This image is saved on this device." : "Portrove uses a local logo or favicon when one is available.";
  const icon = projectMark({ name, path }, option, result => {
    if (source === "auto" && wrapper.contains(icon) && result?.source) note.textContent = result.source;
  });
  wrapper.replaceChildren(icon);
}

async function iconImage(file) {
  if (!file || file.size > 4 * 1024 * 1024) throw new Error("Choose an image no larger than 4 MB.");
  const url = URL.createObjectURL(file);
  try {
    const image = new Image();
    image.src = url;
    await image.decode();
    const size = Math.min(1, 96 / Math.max(image.width, image.height));
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.round(image.width * size));
    canvas.height = Math.max(1, Math.round(image.height * size));
    canvas.getContext("2d").drawImage(image, 0, 0, canvas.width, canvas.height);
    return canvas.toDataURL("image/png");
  } catch {
    throw new Error("This file could not be opened as an image.");
  } finally {
    URL.revokeObjectURL(url);
  }
}

function openForm(project, mode = project && !project.command && !project.avd ? "inspect" : "run") {
  $("project-dialog-title").textContent = project ? "Edit project" : "Add project";
  $("form-error").hidden = true;
  projectForm.reset();
  iconSelection++;
  const savedIcon = projectIcons.get(project?.alias);
  draftIcon = typeof savedIcon === "string" ? savedIcon : undefined;
  iconSource.value = draftIcon ? "custom" : savedIcon === null ? "initials" : "auto";
  $("project-icon-options").open = false;
  projectForm.dataset.editing = project?.alias || "";
  projectFields.namedItem("alias").dataset.manual = project ? "yes" : "";
  for (const key of ["name", "alias", "path", "command", "port", "avd"]) {
    projectFields.namedItem(key).value = project?.[key] ?? "";
  }
  projectFields.namedItem("mode").value = mode;
  $("run-options").open = Boolean(project?.port || project?.avd);
  $("browse-folder").hidden = !window.portroveDesktop;
  syncProjectMode();
  updateAliasPreview();
  updateIconPreview();
  projectDialog.showModal();
  void inspectFolder();
}

function syncProjectMode() {
  const inspect = projectFields.namedItem("mode").value === "inspect";
  $("run-settings").hidden = inspect;
  $("inspect-hint").hidden = !inspect;
  for (const field of ["port", "command", "avd"]) projectFields.namedItem(field).disabled = inspect;
  $("form-error").hidden = true;
}

function updateAliasPreview() {
  const alias = projectFields.namedItem("alias").value;
  const preview = $("alias-preview");
  preview.hidden = !alias;
  preview.replaceChildren("Local address ", el("code", "", `${alias}.localhost${view.data.dashboard_port ? ":" + view.data.dashboard_port : ""}`));
}

function updateAlias() {
  const alias = projectFields.namedItem("alias");
  if (alias.dataset.manual !== "yes") {
    alias.value = projectFields.namedItem("name").value.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "")
      .replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 60).replace(/-$/, "");
  }
  updateAliasPreview();
  updateIconPreview();
}

async function inspectFolder() {
  clearTimeout(folderCheckTimer);
  const sequence = ++folderCheck;
  const path = projectFields.namedItem("path").value.trim();
  const hint = $("folder-hint");
  const suggestions = $("command-suggestions");
  const stack = $("stack-preview");
  stack.hidden = true;
  stack.replaceChildren();
  suggestions.hidden = true;
  suggestions.replaceChildren();
  $("command-hint").textContent = "Select a project folder to check for startup scripts.";
  if (!path) {
    updateIconPreview();
    hint.textContent = window.portroveDesktop ? "Choose a folder or enter its full path." : "Enter the full path to a folder on this PC.";
    return;
  }
  hint.textContent = "Checking folder…";
  try {
    const result = await api("/api/project-preview", "POST", { path });
    if (sequence !== folderCheck || !projectDialog.open) return;
    const name = projectFields.namedItem("name");
    if (!name.value.trim()) {
      name.value = result.name.slice(0, name.maxLength);
      updateAlias();
    }
    hint.textContent = "Folder is ready.";
    updateIconPreview();
    if (result.stack) {
      const heading = el("h3", "", "Detected stack");
      heading.id = "stack-preview-title";
      stack.replaceChildren(heading, stackSummary(result.stack));
      stack.hidden = false;
    } else if (result.stacks?.length) {
      hint.textContent = `Detected ${result.stacks.join(", ")}`;
    }
    if (result.commands.length) {
      $("command-hint").textContent = "Choose a startup command detected in this folder.";
      suggestions.replaceChildren(...result.commands.map(command => {
        const choice = button(command, "button quiet suggestion", () => {
          const input = projectFields.namedItem("command");
          input.value = command;
          input.dispatchEvent(new Event("input", { bubbles: true }));
          input.focus();
        });
        choice.replaceChildren(el("code", "", command));
        return choice;
      }));
      suggestions.hidden = false;
    } else {
      $("command-hint").textContent = "No startup command found. Enter one yourself or choose Inspect only.";
    }
  } catch (error) {
    if (sequence === folderCheck && projectDialog.open) hint.textContent = error.message;
  }
}

$("home").addEventListener("click", () => navigate("inventory"));
$("workspace-activity").addEventListener("click", () => navigate("processes"));
for (const node of document.querySelectorAll("dialog .close")) {
  node.addEventListener("click", () => node.closest("dialog").close());
}
async function navigate(page) {
  view.page = page;
  if (page !== "settings") localStorage.setItem("portrove-last-section", page);
  render();
  if (page === "ports") await refresh(true);
  loadSection(page);
}
for (const node of document.querySelectorAll("[data-page]")) {
  node.addEventListener("click", () => navigate(node.dataset.page));
}

const quickDialog = $("quick-dialog");
const quickQuery = $("quick-query");
const quickResults = $("quick-results");

function showQuickSwitch() {
  quickQuery.value = "";
  populateQuickSwitch();
  quickDialog.showModal();
}

function populateQuickSwitch() {
  const query = quickQuery.value.trim().toLowerCase();
  const items = [
    ...Object.entries(sections).map(([key, title]) => ({ title, action: () => navigate(key) })),
    { title: "Add project", action: () => openForm() },
    { title: "Integrations", action: openIntegrations },
    ...view.data.projects.map(project => ({ title: project.name, detail: project.alias, action: () => showProject(project.alias) })),
  ];
  const results = items.filter(item => `${item.title} ${item.detail || ""}`.toLowerCase().includes(query)).slice(0, 14);
  quickResults.replaceChildren(...(results.length ? results.map(item => {
    const control = button(item.title, "quick-item", () => { quickDialog.close(); return item.action(); });
    if (item.detail) control.append(el("code", "", item.detail));
    return control;
  }) : [el("p", "muted", "No matching projects or views.")]));
}

$("quick-switch").addEventListener("click", showQuickSwitch);
quickQuery.addEventListener("input", populateQuickSwitch);
quickDialog.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    event.preventDefault();
    quickDialog.close();
    return;
  }
  const results = [...quickResults.querySelectorAll("button")];
  if (!results.length) return;
  const index = results.indexOf(document.activeElement);
  if (event.key === "ArrowDown" || (event.key === "ArrowUp" && index >= 0)) {
    event.preventDefault();
    const next = event.key === "ArrowDown" ? results[Math.min(index + 1, results.length - 1)] : results[index - 1] || quickQuery;
    next.focus();
  }
  if (event.key === "Enter" && document.activeElement === quickQuery) {
    event.preventDefault();
    results[0].click();
  }
});
projectFields.namedItem("name").addEventListener("input", updateAlias);
projectForm.addEventListener("input", () => { $("form-error").hidden = true; });
iconSource.addEventListener("change", () => {
  iconSelection++;
  $("choose-project-icon").disabled = false;
  updateIconPreview();
});
$("choose-project-icon").addEventListener("click", () => $("project-icon-file").click());
$("project-icon-file").addEventListener("change", async (event) => {
  const file = event.currentTarget.files[0];
  if (!file) return;
  $("project-icon-file").value = "";
  const sequence = ++iconSelection;
  $("choose-project-icon").disabled = true;
  try {
    const result = await iconImage(file);
    if (sequence !== iconSelection || !projectDialog.open) return;
    draftIcon = result;
    updateIconPreview();
  } catch (error) {
    if (sequence === iconSelection) $("project-icon-note").textContent = error.message;
  } finally {
    if (sequence === iconSelection) $("choose-project-icon").disabled = false;
  }
});
projectFields.namedItem("path").addEventListener("input", () => {
  folderCheck++;
  clearTimeout(folderCheckTimer);
  folderCheckTimer = setTimeout(inspectFolder, 300);
});
projectFields.namedItem("path").addEventListener("change", inspectFolder);
$("run-options").addEventListener("toggle", async (event) => {
  if (!event.currentTarget.open || $("avds").options.length) return;
  try {
    const android = await api("/api/android");
    $("avds").replaceChildren(...android.avds.map(name => { const option = el("option"); option.value = name; return option; }));
  } catch { /* The AVD name can still be entered manually. */ }
});
for (const radio of projectForm.querySelectorAll('[name="mode"]')) radio.addEventListener("change", syncProjectMode);
projectFields.namedItem("alias").addEventListener("input", (event) => {
  event.target.dataset.manual = event.target.value ? "yes" : "";
  updateAliasPreview();
});
$("browse-folder").addEventListener("click", async (event) => {
  clearTimeout(folderCheckTimer);
  const browse = event.currentTarget;
  const path = projectFields.namedItem("path");
  const sequence = folderCheck;
  browse.disabled = true;
  try {
    const selected = await api("/api/desktop/pick-folder", "POST", { path: path.value.trim() });
    if (selected.path && projectDialog.open && sequence === folderCheck) {
      path.value = selected.path;
      await inspectFolder();
    }
  } catch (error) {
    if (projectDialog.open) $("folder-hint").textContent = error.message;
  } finally {
    browse.disabled = false;
  }
});
projectDialog.addEventListener("close", () => {
  folderCheck++;
  iconSelection++;
  $("choose-project-icon").disabled = false;
  clearTimeout(folderCheckTimer);
});
projectForm.addEventListener("submit", async (event) => {
  event.preventDefault();
  const form = event.currentTarget;
  const { name, alias, path, command, port, avd, mode } = Object.fromEntries(new FormData(form));
  const body = { name, alias, path: path.trim(), command: command?.trim() || "", port: port ? Number(port) : null, avd: avd?.trim() || null };
  const errorBox = $("form-error");
  errorBox.hidden = true;
  if (mode === "run" && !body.command && !body.avd) {
    errorBox.textContent = "Enter a startup command, choose an emulator, or select Inspect only.";
    errorBox.hidden = false;
    projectFields.namedItem("command").focus();
    return;
  }
  if (iconSource.value === "custom" && !draftIcon) {
    errorBox.textContent = "Choose an image or select another icon source.";
    errorBox.hidden = false;
    $("project-icon-options").open = true;
    $("choose-project-icon").focus();
    return;
  }
  const icon = iconSource.value === "custom" ? draftIcon : iconSource.value === "initials" ? null : undefined;
  const edit = form.dataset.editing;
  const submit = form.querySelector("[type=submit]");
  submit.disabled = true;
  try {
    const project = await api(edit ? "/api/projects/" + edit : "/api/projects", edit ? "PUT" : "POST", body);
    saveIconPreference(project.alias, icon, edit || project.alias);
    if (edit && edit !== project.alias && pins.delete(edit)) { pins.add(project.alias); savePins(); }
    view.details.delete(edit);
    view.disk.delete(edit);
    view.page = "projects";
    view.tab = "summary";
    $("project-dialog").close();
    await refresh(true);
    view.alias = project.alias;
    render();
    await loadDetails(project.alias);
  } catch (error) {
    errorBox.textContent = error.message;
    errorBox.hidden = false;
  } finally {
    submit.disabled = false;
  }
});
const integrationHelp = {
  codex: ["Codex", "Register Portrove with `codex mcp add` or add the TOML below to Codex's MCP settings."],
  antigravity: ["Antigravity", "Add Portrove to the MCP Servers configuration (mcp_config.json) using the JSON below."],
  claude: ["Claude Code", "Register Portrove as a local stdio server with `claude mcp add` or use the project's .mcp.json."],
  other: ["your local MCP client", "Use the command and argument array to register a local stdio server."],
};
let setupPrompt = "";
function updateIntegration() {
  const client = document.querySelector('[name="mcp-client"]:checked').value;
  const command = view.data.executable || "C:\\Path\\portrove.exe";
  const args = view.data.data_dir ? ["mcp", "--data-dir", view.data.data_dir] : ["mcp"];
  const server = client === "claude" ? { type: "stdio", command, args } : { command, args };
  const config = client === "codex"
    ? `[mcp_servers.portrove]\ncommand = ${JSON.stringify(command)}\nargs = ${JSON.stringify(args)}`
    : JSON.stringify({ mcpServers: { portrove: server } }, null, 2);
  $("mcp-config").textContent = config;
  setupPrompt = `Connect my local Portrove installation to ${integrationHelp[client][0]} on this Windows PC. ${integrationHelp[client][1]} Preserve all existing servers and settings. Use the following exact executable and arguments. If Portrove is already registered, verify its entry before changing it. Verify that the Portrove tools are available (for example, portrove_status), and tell me if I need to open a new chat to load them. Do not start or stop any projects while setting it up.\n\n${config}`;
  $("mcp-prompt").textContent = setupPrompt;
  $("mcp-prompt").scrollTop = 0;
  $("copy-result").textContent = "";
}
for (const option of document.querySelectorAll('[name="mcp-client"]')) option.addEventListener("change", updateIntegration);
function openIntegrations() {
  updateIntegration();
  $("integrations-dialog").showModal();
}
$("copy-config").addEventListener("click", async () => {
  try {
    await navigator.clipboard.writeText($("mcp-config").textContent);
    $("copy-result").textContent = "Copied";
  } catch (error) {
    $("copy-result").textContent = error.message;
  }
});
$("copy-prompt").addEventListener("click", async () => {
  try {
    await navigator.clipboard.writeText(setupPrompt);
    $("copy-result").textContent = "Prompt copied";
  } catch (error) { $("copy-result").textContent = error.message; }
});
$("shutdown").addEventListener("click", async () => {
  if (!await confirmAction("Quit Portrove", "Portrove will stop every run it manages.", "Quit")) return;
  try {
    await api("/api/shutdown", "POST");
    if (window.portroveDesktop) {
      location.assign("/__portrove_exit");
      return;
    }
    notice("Portrove quit.");
    await refresh();
  } catch (error) {
    notice(error.message);
  }
});
document.addEventListener("click", (event) => {
  const open = main.querySelector(".action-menu[open]");
  if (open && !open.contains(event.target)) open.open = false;
});
document.addEventListener("keydown", (event) => {
  const open = main.querySelector(".action-menu[open]");
  if (event.key === "Escape" && open) {
    open.open = false;
    open.querySelector("summary").focus();
  }
  if (event.defaultPrevented || document.querySelector("dialog[open]") || !view.ready) return;
  if (event.ctrlKey && event.key.toLowerCase() === "k") {
    event.preventDefault();
    if (!event.repeat) showQuickSwitch();
  }
  if (event.ctrlKey && event.key.toLowerCase() === "n") {
    event.preventDefault();
    if (!event.repeat) openForm();
  }
  if (event.key === "/" && !event.target.matches("input, select, textarea, [contenteditable]")) {
    const search = main.querySelector('input[type="search"]');
    if (search) { event.preventDefault(); search.focus(); }
  }
});
let pollTimer;
let desktopHidden = false;
function schedulePoll(delay = 0) {
  clearTimeout(pollTimer);
  if (document.hidden || desktopHidden) return;
  pollTimer = setTimeout(async () => {
    await refresh();
    const interval = Object.hasOwn(refreshRates, workspacePreferences.refresh) ? workspacePreferences.refresh : defaults.refresh;
    schedulePoll(!view.ready && performance.now() < bootDeadline ? 200 : interval);
  }, delay);
}
document.addEventListener("visibilitychange", () => schedulePoll());
window.addEventListener("portrove:visibility", (event) => {
  desktopHidden = event.detail === true;
  schedulePoll();
});
schedulePoll();
