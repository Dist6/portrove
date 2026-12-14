const assert = require('node:assert/strict');
const { execFileSync, spawn } = require('node:child_process');
const fs = require('node:fs');
const net = require('node:net');
const path = require('node:path');
const { setTimeout: sleep } = require('node:timers/promises');

const binary = path.resolve(process.argv[2] || 'target/release/portrove.exe');
const rounds = Number(process.argv[3] || 3);
assert(Number.isInteger(rounds) && rounds > 0, 'Provide a positive number of rounds');
const edge = [process.env['ProgramFiles(x86)'], process.env.ProgramFiles]
  .filter(Boolean).map(root => path.join(root, 'Microsoft/Edge/Application/msedge.exe'))
  .find(file => fs.existsSync(file));
assert(edge && fs.existsSync(binary), 'Microsoft Edge and a Portrove release build are required');
const scratch = fs.mkdtempSync(path.resolve('target/window-benchmark-'));
const profiles = { Edge: path.join(scratch, 'edge'), Tauri: path.join(scratch, 'webview') };
const projects = ['Studio Web', 'API local', 'App móvil', 'Worker', 'Documentación']
  .map((name, index) => ({ name, alias: `benchmark-${index}`, path: scratch,
    command: index ? '' : 'node fixture.cjs', port: null, avd: null }));
fs.writeFileSync(path.join(scratch, 'projects.json'), JSON.stringify(projects));
fs.writeFileSync(path.join(scratch, 'window-settings.json'), JSON.stringify({release_window_on_close: false}));
fs.writeFileSync(path.join(scratch, 'fixture.cjs'), `require('node:http')
  .createServer((_, res) => res.end('ok')).listen(Number(process.env.PORT), '127.0.0.1');`);

async function until(check, label, timeout = 15000) {
  const deadline = performance.now() + timeout;
  while (performance.now() < deadline) {
    try {
      const result = await check();
      if (result) return result;
    } catch {}
    await sleep(80);
  }
  throw Error(`Timed out waiting for ${label}`);
}

async function freePort() {
  const server = net.createServer();
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address();
  await new Promise(resolve => server.close(resolve));
  return port;
}

async function debuggerSession(port, url) {
  const address = `http://127.0.0.1:${port}`;
  const tab = await until(async () => {
    const tabs = await (await fetch(`${address}/json/list`)).json();
    return tabs.find(item => item.type === 'page' && item.url === url);
  }, `dashboard DevTools target on ${port}`);
  const ws = new WebSocket(tab.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener('open', resolve, { once: true });
    ws.addEventListener('error', reject, { once: true });
  });
  let next = 0;
  const pending = new Map();
  ws.addEventListener('message', event => {
    const { id, result, error } = JSON.parse(event.data);
    pending.get(id)?.(error || result?.exceptionDetails, result);
  });
  function command(method, params) {
    const id = ++next;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        pending.delete(id);
        reject(Error(`DevTools did not answer ${method}`));
      }, 2000);
      pending.set(id, (error, result) => {
        clearTimeout(timer);
        pending.delete(id);
        if (error) reject(Error(JSON.stringify(error)));
        else resolve(result);
      });
      ws.send(JSON.stringify({ id, method, params }));
    });
  }
  return {
    command,
    async eval(expression) {
      return (await command('Runtime.evaluate', { expression, returnByValue: true })).result.value;
    },
    close: () => ws.close(),
  };
}

function powershell(code, variables) {
  return execFileSync('pwsh.exe', ['-NoProfile', '-NonInteractive', '-Command', code], {
    windowsHide: true, encoding: 'utf8', env: { ...process.env, ...variables }, timeout: 15000,
  }).trim();
}

function sampleWindow(pid, profile) {
  return JSON.parse(powershell(`
    $ErrorActionPreference = 'Stop'
    $ids = [Collections.Generic.HashSet[int]]::new()
    [void]$ids.Add([int]$env:PORTROVE_TEST_PID)
    $rows = Get-CimInstance Win32_Process
    foreach ($row in $rows) {
        if ($row.CommandLine -and $row.CommandLine.IndexOf($env:PORTROVE_TEST_PROFILE, [StringComparison]::OrdinalIgnoreCase) -ge 0 -and $row.Name -in @('msedge.exe', 'msedgewebview2.exe')) {
            [void]$ids.Add($row.ProcessId)
        }
    }
    do {
        $count = $ids.Count
        foreach ($row in $rows) {
            if ($ids.Contains($row.ParentProcessId) -and $row.Name -in @('msedge.exe', 'msedgewebview2.exe')) {
                [void]$ids.Add($row.ProcessId)
            }
        }
    } while ($count -ne $ids.Count)
    $before = @{}
    $timer = [Diagnostics.Stopwatch]::StartNew()
    Get-Process -Id @($ids) -ErrorAction SilentlyContinue | ForEach-Object { $before[$_.Id] = $_.CPU }
    Start-Sleep -Milliseconds 3500
    $after = @(Get-Process -Id @($ids) -ErrorAction SilentlyContinue)
    $cpu = ($after | ForEach-Object { if ($before.ContainsKey($_.Id)) { $_.CPU - $before[$_.Id] } } | Measure-Object -Sum).Sum
    [pscustomobject]@{
        processes = $after.Count
        cpuPctOfCore = [math]::Round(100 * $cpu / $timer.Elapsed.TotalSeconds, 2)
        privateMiB = [math]::Round(($after | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB, 1)
    } | ConvertTo-Json -Compress
  `, { PORTROVE_TEST_PID: String(pid), PORTROVE_TEST_PROFILE: profile }));
}

function windowAction(pid, action) {
  powershell(`
    $ErrorActionPreference = 'Stop'
    $window = Get-Process -Id $env:PORTROVE_TEST_PID
    if (-not $window.MainWindowHandle) { throw 'No desktop window found' }
    if ($env:PORTROVE_TEST_ACTION -eq 'close') {
        if (-not $window.CloseMainWindow()) { throw 'Could not close window' }
    } else {
        Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class PortroveTestWindow { [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr hWnd, int command); }'
        $command = if ($env:PORTROVE_TEST_ACTION -eq 'minimize') { 6 } else { 9 }
        if (-not [PortroveTestWindow]::ShowWindowAsync($window.MainWindowHandle, $command)) { throw 'Could not change window state' }
    }
  `, { PORTROVE_TEST_PID: String(pid), PORTROVE_TEST_ACTION: action });
}

async function measure(mode, url, api, runId, verify, shutdown) {
  const port = await freePort();
  const profile = profiles[mode];
  const start = performance.now();
  const child = mode === 'Edge'
    ? spawn(edge, [`--app=${url}`, `--user-data-dir=${profile}`, `--remote-debugging-port=${port}`,
      '--no-first-run', '--no-default-browser-check'], { stdio: 'ignore' })
    : spawn(binary, ['dashboard', '--data-dir', scratch], { stdio: 'ignore', env: {
      ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
    } });
  let debug;
  try {
    debug = await debuggerSession(port, mode === 'Tauri' ? 'http://portrove-ui.localhost/' : url);
    await until(() => debug.eval(`document.querySelectorAll('.inventory-project').length === ${projects.length}
      && document.querySelector('.status-pill.running')?.textContent === 'Running'`), `${mode} inventory`);
    const startupMs = Math.round(performance.now() - start);
    await sleep(2000);
    const stats = sampleWindow(child.pid, profile);
    assert(stats.processes >= 2, `Incomplete capture of ${mode} processes`);
    if (verify && mode === 'Tauri') {
      assert(await debug.eval('window.portroveDesktop === true'));
      const count = route => debug.eval(`performance.getEntriesByType('resource').filter(r => new URL(r.name).pathname === '${route}').length`);
      await debug.eval("window.benchmarkRow = document.querySelector('.inventory-project')");
      const before = await count('/api/overview');
      await until(async () => await count('/api/overview') > before, 'project refresh');
      assert(await debug.eval("window.benchmarkRow === document.querySelector('.inventory-project')"));
      assert.equal(await count('/api/status'), 0);
      await debug.eval("document.querySelector('[data-page=ports]').click()");
      await until(() => count('/api/status'), 'complete port inventory');
      await debug.eval("document.querySelector('[data-page=inventory]').click()");
      await until(() => debug.eval("document.querySelector('.inventory-project') !== null"), 'projects view');
      windowAction(child.pid, 'minimize');
      await sleep(500);
      const minimized = await count('/api/overview');
      await sleep(3400);
      assert.equal(await count('/api/overview'), minimized, 'A minimized window still polls the supervisor');
      windowAction(child.pid, 'restore');
      await until(async () => await count('/api/overview') > minimized, 'window refresh after restore');
    }
    if (shutdown) {
      await debug.eval("document.querySelector('#shutdown').click()");
      await debug.eval("document.querySelector('#confirm-accept').click()");
      await until(() => child.exitCode === 0, 'Tauri exit after confirmed shutdown');
      await until(async () => {
        try { await api('/api/ping'); } catch { return true; }
      }, 'supervisor shutdown');
    } else if (mode === 'Tauri') {
      windowAction(child.pid, 'close');
      await until(() => debug.eval('desktopHidden'), 'Tauri hides to the tray');
      assert.equal(child.exitCode, null);
      assert((await api('/api/overview')).runs.some(run => run.id === runId), 'Hiding to the tray stopped the project');
      await debug.eval('location.assign("/__portrove_exit"); true').catch(() => {});
      await until(() => child.exitCode === 0, 'Tauri test window exit');
    } else {
      await debug.command('Browser.close').catch(() => {});
    }
    await until(async () => {
      try { await fetch(`http://127.0.0.1:${port}/json/version`); } catch { return true; }
    }, `${mode} debugger exit`);
    if (!shutdown) {
      assert((await api('/api/overview')).runs.some(run => run.id === runId), 'Closing the window stopped the project');
    }
    return { mode, startupMs, ...stats };
  } finally {
    debug?.close();
    if (child.exitCode === null) child.kill();
  }
}

function median(values) {
  const sorted = [...values].sort((a, b) => a - b);
  const middle = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
}

async function main() {
  const supervisor = spawn(binary, ['serve', '--port', '0', '--data-dir', scratch], {
    windowsHide: true, stdio: 'ignore',
  });
  let shutdown;
  try {
    const endpoint = await until(() => JSON.parse(fs.readFileSync(path.join(scratch, 'server.json'))), 'supervisor');
    const url = `http://127.0.0.1:${endpoint.port}/`;
    async function api(route, body, method = body ? 'POST' : 'GET') {
      const response = await fetch(new URL(route, url), {
        method, body: body ? JSON.stringify(body) : undefined,
        headers: { Authorization: `Bearer ${endpoint.token}`, 'Content-Type': 'application/json', Connection: 'close' },
      });
      assert(response.ok, `${route}: ${response.status}`);
      return response.json();
    }
    shutdown = () => api('/api/shutdown', {});
    await until(async () => (await api('/api/ping')).app === 'Portrove', 'supervisor HTTP readiness');
    const run = await api('/api/runs', { alias: projects[0].alias, origin: 'Benchmark' });
    await until(async () => (await api('/api/overview')).runs.find(item => item.id === run.id && item.url), 'test project listener');
    const samples = [];
    for (let round = 0; round < rounds; round++) {
      const last = round === rounds - 1;
      const order = round % 2 && !last ? ['Tauri', 'Edge'] : ['Edge', 'Tauri'];
      for (const mode of order) {
        const sample = await measure(mode, url, api, run.id, round === 0, last && mode === 'Tauri');
        samples.push({ round: round + 1, ...sample });
        console.log(samples.at(-1));
      }
    }
    const medians = ['Edge', 'Tauri'].map(mode => {
      const group = samples.filter(sample => sample.mode === mode);
      const metrics = ['startupMs', 'privateMiB', 'cpuPctOfCore', 'processes'];
      return { mode, ...Object.fromEntries(metrics.map(key => [key, median(group.map(sample => sample[key]))])) };
    });
    const result = path.join(scratch, 'result.json');
    fs.writeFileSync(result, JSON.stringify({ medians, samples }, null, 2) + '\n');
    console.table(medians);
    console.log(result);
  } finally {
    await shutdown?.().catch(() => {});
    if (supervisor.exitCode === null) supervisor.kill();
  }
}

main().catch(error => { console.error(error); process.exitCode = 1; });
