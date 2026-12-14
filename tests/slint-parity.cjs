const assert = require('node:assert/strict');
const { execFileSync, spawn } = require('node:child_process');
const fs = require('node:fs');
const http = require('node:http');
const path = require('node:path');
const { setTimeout: delay } = require('node:timers/promises');

const tauri = path.resolve(process.argv[2] || 'target/portrove-low-memory/portrove.exe');
const slint = process.argv[3] && path.resolve(process.argv[3]);
assert(fs.existsSync(tauri) && (!slint || fs.existsSync(slint)), 'Provide the Portrove executables.');
const out = path.resolve('target/portrove-parity');
fs.mkdirSync(out, { recursive: true });
const profile = fs.mkdtempSync(path.join(out, 'session-'));
const projectPath = path.join(profile, 'Studio Web');
fs.mkdirSync(projectPath);
fs.writeFileSync(path.join(profile, 'window-settings.json'), JSON.stringify({ quit_on_close: true }));
const token = require('node:crypto').randomBytes(16).toString('hex');
const viewport = { width: 1200, height: 780 };
const projects = [{ name: 'Studio Web', alias: 'studio-web', path: projectPath, command: 'npm run dev', port: 5173, avd: 'Pixel_8_API_35' }];
const runs = [{ id: '1'.repeat(32), alias: 'studio-web', origin: 'Manual', port: 5173, requested_port: 5173,
  pids: [14632, 18048, 21456], cpu: 0.4, ram: 139 * 1048576, age: 34, ports: [5173], emulator: 'emulator-5560' }];
const ports = [
  [135, '0.0.0.0', 'svchost.exe', 1092, false], [445, '0.0.0.0', 'System', 4, false],
  [3000, '127.0.0.1', 'node.exe', 11440, false], [5173, '127.0.0.1', 'node.exe', 18048, true],
  [5432, '127.0.0.1', 'postgres.exe', 18272, false], [8080, '::1', 'java.exe', 3716, false],
  [9229, '127.0.0.1', 'svchost.exe', 1544, false],
].map(([port, ip, name, pid, managed]) => ({ port, ip, name, pid, managed }));
const processes = [
  ['Code.exe', 1250, 1024, 786], ['emulator.exe', 21456, 14632, 614], ['node.exe', 18048, 14632, 135],
  ['postgres.exe', 18272, 660, 47], ['cargo.exe', 12580, 1024, 32], ['cmd.exe', 14632, 1250, 4],
].map(([name, pid, parent_pid, memory]) => ({ name, pid, parent_pid, ram: memory * 1048576 }));
const devices = [
  { serial: 'emulator-5560', model: 'Pixel 8 API 35', emulator: true, status: 'device', project: 'studio-web' },
  { serial: 'TESTPHONE', model: 'Test Phone', emulator: false, status: 'device', project: null },
  { serial: 'LOCKED', model: null, emulator: false, status: 'unauthorized', project: null },
];
const avds = ['Pixel_8_API_35', 'Pixel_Tablet'].map(name => {
  const location = path.join(profile, 'avd', name + '.avd');
  fs.mkdirSync(location, { recursive: true });
  fs.writeFileSync(path.join(location, 'config.ini'), 'hw.ramSize=2560\ndisk.dataPartition.size=6G\n');
  return { name, path: location, config_available: true, ram_mib: 2560, disk_bytes: 6442450944,
    projects: name === 'Pixel_8_API_35' ? [{ name: 'Studio Web', alias: 'studio-web' }] : [] };
});
const android = { devices, avds, notice: null, application_ids: [{ name: 'Studio Web', alias: 'studio-web', package: 'dev.studio.web' }] };
const inspected = { serial: 'emulator-5560', free_bytes: 6120000000, packages: ['dev.studio.web', 'dev.fixture.tools'] };
const fixtures = {
  '/api/ping': { app: 'Portrove' }, '/api/processes': processes, '/api/android/workspace': android,
  '/api/android/device': inspected, '/api/android/recommend': { minimum_free_mib: 512, recommended: inspected },
  '/api/project-icon': null, '/api/shutdown': { stopped: true },
};

async function waitFor(test, message, timeout = 18000) {
  const end = Date.now() + timeout;
  do {
    try { const value = await test(); if (value) return value; } catch {}
    await delay(100);
  } while (Date.now() < end);
  throw Error(message);
}

function listen(server) {
  return new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(0, '127.0.0.1', () => resolve(server.address().port));
  });
}

async function connectDebugger(port) {
  const list = await (await fetch('http://127.0.0.1:' + port + '/json/list', { signal: AbortSignal.timeout(1500) })).json();
  const page = list.find(tab => tab.url === 'http://portrove-ui.localhost/');
  if (!page) return;
  const socket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    socket.addEventListener('open', resolve, { once: true });
    socket.addEventListener('error', reject, { once: true });
  });
  let sequence = 0;
  function send(method, params = {}) {
    return new Promise((resolve, reject) => {
      const id = ++sequence;
      const timer = setTimeout(() => { socket.removeEventListener('message', onMessage); reject(Error(method + ' timed out')); }, 5000);
      function onMessage(event) {
        const payload = JSON.parse(event.data);
        if (payload.id !== id) return;
        clearTimeout(timer);
        socket.removeEventListener('message', onMessage);
        if (payload.error || payload.result?.exceptionDetails) reject(Error(JSON.stringify(payload.error || payload.result.exceptionDetails)));
        else resolve(payload.result);
      }
      socket.addEventListener('message', onMessage);
      socket.send(JSON.stringify({ id, method, params }));
    });
  }
  return {
    evaluate: async expression => (await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true })).result.value,
    screenshot: () => send('Page.captureScreenshot', { format: 'png' }),
    close: () => socket.close(),
  };
}

const powershell = path.join(process.env.SystemRoot, 'System32', 'WindowsPowerShell', 'v1.0', 'powershell.exe');
function windowProbe(pid, action, output) {
  const args = ['-NoProfile', '-NonInteractive', '-File', path.resolve('tests/support/window-probe.ps1'),
    '-OwnerId', String(pid), '-Action', action, '-Width', String(viewport.width), '-Height', String(viewport.height)];
  if (output) args.push('-File', output);
  return execFileSync(powershell, args, { windowsHide: true, encoding: 'utf8', timeout: 10000 }).trim();
}
function click(pid, x, y) {
  assert(Number.isInteger(pid) && Number.isInteger(x) && Number.isInteger(y));
  const script = `Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class ParityInput {
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr wParam, IntPtr lParam);
  public static void Click(IntPtr hwnd, int x, int y) {
    IntPtr point = new IntPtr((y << 16) | x);
    PostMessage(hwnd,0x0200,IntPtr.Zero,point);
    PostMessage(hwnd,0x0201,new IntPtr(1),point);
    PostMessage(hwnd,0x0202,IntPtr.Zero,point);
  }
}
'@
$hwnd=(Get-Process -Id ${pid}).MainWindowHandle
if (!$hwnd) { throw 'Dashboard is not visible.' }
[ParityInput]::Click($hwnd, ${x}, ${y})`;
  execFileSync(powershell, ['-NoProfile', '-NonInteractive', '-Command', script], { windowsHide: true, timeout: 10000 });
}

const measure = `(() => {
  const selectors = ['main', '.headerline', 'h1', '.path', '.page-controls', '.filter', '.switch-control', '.switch-track',
    'section.card', '.section-head', '.section-body', 'table', 'thead', 'thead th', 'tbody tr:first-child td', 'tbody .button'];
  return Object.fromEntries(selectors.map(selector => [selector, [...document.querySelectorAll('main ' + selector + ', ' +
    (selector === 'main' ? 'main' : 'main ' + selector))].slice(0, 28).map(element => {
    const r = element.getBoundingClientRect();
    return [element.textContent.trim().slice(0, 64), ...[r.x, r.y, r.width, r.height].map(v => Math.round(v * 10) / 10)];
  })]));
})()`;

async function main() {
  const requests = [];
  const server = http.createServer((request, response) => {
    if (request.headers.authorization !== 'Bearer ' + token) return response.writeHead(401).end();
    requests.push(request.method + ' ' + request.url);
    const body = Object.hasOwn(fixtures, request.url) ? fixtures[request.url] : { error: 'Unknown route.' };
    const json = JSON.stringify(body);
    request.resume();
    response.writeHead(body?.error ? 400 : 200, { 'Content-Type': 'application/json', 'Content-Length': Buffer.byteLength(json), Connection: 'close' });
    response.end(json);
  });
  const port = await listen(server);
  const snapshot = { projects, runs, ports, last_runs: [], dashboard_port: port, executable: tauri };
  fixtures['/api/status'] = snapshot;
  fixtures['/api/overview'] = snapshot;
  fs.writeFileSync(path.join(profile, 'server.json'), JSON.stringify({ port, token }));
  const debugSocketReservation = http.createServer();
  const debugPort = await listen(debugSocketReservation);
  await new Promise(resolve => debugSocketReservation.close(resolve));
  const launch = ['dashboard', '--data-dir', profile, '--port', '0'];
  const sessions = [];
  let debug;
  try {
    const baseline = spawn(tauri, launch, {
      stdio: 'ignore', env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=' + debugPort },
    });
    sessions.push(baseline);
    debug = await waitFor(() => connectDebugger(debugPort), 'The isolated Tauri reference did not open.');
    await waitFor(() => windowProbe(baseline.pid, 'resize'), 'Tauri window was not available.');
    await waitFor(() => debug.evaluate('typeof view === "object" && !!view.token && document.fonts.check("15px Geist")'), 'The Tauri reference did not finish loading.');
    assert.equal(await debug.evaluate('JSON.stringify([innerWidth, innerHeight, devicePixelRatio])'), '[1200,780,1]');
    await debug.evaluate(`(function () {
      const values = ${JSON.stringify(fixtures)};
      const real = api;
      api = async (route, ...args) => Object.hasOwn(values, route) ? values[route] : real(route, ...args);
      view.data = ${JSON.stringify(snapshot)};
      view.portsReady = true;
      view.android = values["/api/android/workspace"];
      view.osProcesses = values["/api/processes"];
      return true;
    })()`);
    const layouts = {};
    for (const [name, expression] of [
      ['ports', 'view.page = "ports"; view.allPorts = false'],
      ['ports-all', 'view.page = "ports"; view.allPorts = true'],
      ['processes', 'view.page = "processes"; view.showProcesses = false'],
      ['processes-all', 'view.page = "processes"; view.showProcesses = true'],
      ['android', 'view.page = "android"; view.androidSelection = null; view.androidRecommendation = null'],
      ['android-detail', 'view.page = "android"; await recommendEmulator(); await inspectAndroid("emulator-5560")'],
    ]) {
      await debug.evaluate(`(async () => { ${expression}; render(); window.scrollTo(0,0); return true; })()`);
      await delay(180);
      layouts[name] = await debug.evaluate(measure);
      const result = await debug.screenshot();
      fs.writeFileSync(path.join(out, 'tauri-' + name + '.png'), Buffer.from(result.data, 'base64'));
    }
    fs.writeFileSync(path.join(out, 'tauri-layout.json'), JSON.stringify(layouts, null, 2));
    await debug.evaluate('location.assign("/__portrove_exit"); true').catch(() => {});
    debug.close();
    debug = undefined;
    await waitFor(() => baseline.exitCode !== null, 'The isolated Tauri reference did not close.');
    if (!slint) return;
    const started = requests.length;
    const preview = spawn(slint, launch, { stdio: 'ignore' });
    sessions.push(preview);
    assert.deepEqual(JSON.parse(await waitFor(() => windowProbe(preview.pid, 'resize'), 'Slint did not open.')), viewport);
    await delay(750);
    for (const [name, x, y] of [
      ['ports', 75, 132], ['ports-all', 1064, 190],
      ['processes', 75, 172], ['processes-all', 1021, 162],
      ['android', 75, 212], ['android-detail', 1076, 119],
    ]) {
      click(preview.pid, x, y);
      await delay(800);
      if (name === 'android-detail') { click(preview.pid, 1080, 196); await delay(650); }
      windowProbe(preview.pid, 'capture', path.join(out, 'slint-' + name + '.png'));
    }
    const exercised = requests.slice(started);
    for (const route of ['GET /api/status', 'GET /api/processes', 'GET /api/android/workspace',
      'POST /api/android/recommend', 'POST /api/android/device']) {
      assert(exercised.includes(route), 'Slint did not exercise ' + route);
    }
    windowProbe(preview.pid, 'close');
    await waitFor(() => preview.exitCode !== null, 'Slint did not close its test window.');
  } finally {
    debug?.close();
    for (const child of sessions) if (child.exitCode === null && child.signalCode === null) child.kill();
    server.closeAllConnections();
    await new Promise(resolve => server.close(resolve));
    for (const child of sessions) {
      await waitFor(() => child.exitCode !== null || child.signalCode !== null, 'A parity test process did not exit.');
    }
  }
}

main().catch(error => { console.error(error.stack); process.exitCode = 1; });
