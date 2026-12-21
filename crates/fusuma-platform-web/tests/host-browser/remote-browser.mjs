// Browser-specific adapter for the actual host fixture. The Nushell driver owns
// source/build provenance and artifact policy; this module owns only Chromium
// CDP, the fixture's allow-listed loopback server and browser evidence.
import {spawn} from 'node:child_process';
import {createServer} from 'node:http';
import {mkdir, mkdtemp, readFile, writeFile} from 'node:fs/promises';
import {resolve, join} from 'node:path';
import {Protocol} from './remote-cdp.mjs';
import {validateCpu, validateAx, validateTrustedKey, validateDeadline} from './remote-policy.mjs';

const root = resolve(import.meta.dirname, '../../../..');
process.chdir(root);
const out = resolve('target/audit-web');
const host = 'crates/fusuma-platform-web/tests/host-browser';
const deadline = 'crates/fusuma-platform-web/tests/deadline-browser';
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
const save = async (name, data) => writeFile(join(out, name), JSON.stringify(data, null, 2) + '\n');

// A strict allow-list: the browser can read only the test HTML/JS and the two
// generated wasm packages. No workspace files or network-facing bind address.
async function server() {
  const files = new Map([
    ['/host/', [`${host}/index.html`, 'text/html; charset=utf-8']],
    ['/host/host-regression.js', [`${host}/host-regression.js`, 'text/javascript']],
    ['/host/result-policy.mjs', [`${host}/result-policy.mjs`, 'text/javascript']],
    ['/examples/showcase-web/pkg/fusuma_showcase_web.js', ['examples/showcase-web/pkg/fusuma_showcase_web.js', 'text/javascript']],
    ['/examples/showcase-web/pkg/fusuma_showcase_web_bg.wasm', ['examples/showcase-web/pkg/fusuma_showcase_web_bg.wasm', 'application/wasm']],
    ['/deadline/', [`${deadline}/index.html`, 'text/html; charset=utf-8']],
    ['/deadline/pkg/fusuma_web_deadline_browser_regression.js', ['target/audit-web/deadline/pkg/fusuma_web_deadline_browser_regression.js', 'text/javascript']],
    ['/deadline/pkg/fusuma_web_deadline_browser_regression_bg.wasm', ['target/audit-web/deadline/pkg/fusuma_web_deadline_browser_regression_bg.wasm', 'application/wasm']],
  ]);
  const http = createServer(async (req, res) => {
    const item = files.get(new URL(req.url, 'http://127.0.0.1').pathname);
    if (!item || req.method !== 'GET') { res.writeHead(404).end(); return; }
    try { const data = await readFile(item[0]); res.writeHead(200, {'content-type': item[1], 'cache-control': 'no-store'}).end(data); }
    catch { res.writeHead(404).end(); }
  });
  await new Promise((ok, fail) => { http.once('error', fail); http.listen(0, '127.0.0.1', ok); });
  return {http, url: `http://127.0.0.1:${http.address().port}`};
}

async function launch(browser) {
  const profile = await mkdtemp(join(out, 'chrome-'));
  const child = spawn(browser, ['--headless=new', '--disable-gpu', '--no-sandbox', '--disable-dev-shm-usage',
    '--touch-events=enabled', '--force-device-scale-factor=1', '--window-size=1440,1000',
    '--remote-debugging-port=0', `--user-data-dir=${profile}`, 'about:blank'], {stdio: 'ignore'});
  let failed;
  child.once('error', error => { failed = String(error); });
  child.once('exit', (code, signal) => { failed = `Chromium exited: ${code ?? signal}`; });
  let info;
  for (let i = 0; i < 200 && !info; i++) {
    if (failed) throw new Error(failed);
    try { info = (await readFile(join(profile, 'DevToolsActivePort'), 'utf8')).trim().split('\n'); } catch { await sleep(50); }
  }
  if (!info || !/^\d+$/.test(info[0]) || !info[1]?.startsWith('/devtools/browser/')) {
    child.kill(); throw new Error('Chromium DevTools port not available');
  }
  const ws = new WebSocket(`ws://127.0.0.1:${info[0]}${info[1]}`);
  try {
    await new Promise((ok, fail) => {
      const timer = setTimeout(() => fail(new Error('Chromium DevTools connection timed out')), 10000);
      ws.addEventListener('open', () => { clearTimeout(timer); ok(); }, {once: true});
      ws.addEventListener('error', error => { clearTimeout(timer); fail(error); }, {once: true});
    });
  } catch (error) { ws.close(); child.kill(); throw error; }
  return {child, ws, cdp: new Protocol(ws)};
}
async function run(browserPath) {
  const report = {schema: 1, run_id: process.env.GITHUB_RUN_ID || null,
    attempt: process.env.GITHUB_RUN_ATTEMPT || null, cases: {},
    scope: {host: 'real gallery CPU in headless Chromium', composition: 'synthetic only',
      keyboard: 'browser-injected trusted input, not physical hardware', accessibility: 'Chromium AX tree, not screen reader',
      deadline: 'private-module fixture, not integrated host deadline failure', gpuLoss: 'not run', osIme: 'not run'}};
  let web, browser;
  try {
    web = await server(); browser = await launch(browserPath);
    const {cdp} = browser;
    const target = await cdp.call('Target.createTarget', {url: 'about:blank'});
    const {sessionId: session} = await cdp.call('Target.attachToTarget', {targetId: target.targetId, flatten: true});
    for (const name of ['Page.enable', 'Runtime.enable', 'DOM.enable', 'Accessibility.enable']) await cdp.call(name, {}, session);
    const check = async (name, fn) => {
      try { report.cases[name] = {outcome: 'pass', detail: await fn()}; }
      catch (error) { report.cases[name] = {outcome: 'fail', error: String(error)}; }
    };
    await cdp.call('Page.navigate', {url: `${web.url}/host/?page=Text&still=1&stats=1&renderer=cpu`}, session);
    let fid;
    await check('host_ready', async () => {
      for (let i = 0; i < 200; i++) {
        if (await cdp.evaluate(session, `typeof window.hostAudit === 'object'`)) {
          const detail = await cdp.evaluate(session, 'window.hostAudit.ready()', 20000);
          if (detail.renderer !== 'sumie' || !/^\d+$/.test(detail.textFieldFid)) throw new Error('wrong renderer or field id');
          fid = detail.textFieldFid; return detail;
        }
        await sleep(50);
      }
      throw new Error('actual host API never started');
    });
    await check('cpu_suite', async () => {
      if (!fid) throw new Error('host startup failed');
      const result = await cdp.evaluate(session, 'window.hostAudit.runCpuSuite()', 170000);
      // Preserve the complete subresults on failure, not just the error string.
      report.cpu = result;
      if (validateCpu(result) !== fid) throw new Error('host field identity changed');
      return {steps: result.steps.length};
    });
    await check('chromium_accessibility_tree', async () => {
      if (!fid) throw new Error('host startup failed');
      const {root: dom} = await cdp.call('DOM.getDocument', {}, session);
      const {nodeId} = await cdp.call('DOM.querySelector', {nodeId: dom.nodeId, selector: `#fusuma-a11y input[data-fid="${fid}"]`}, session);
      if (!nodeId) throw new Error('selected semantic input is missing');
      const {nodes} = await cdp.call('Accessibility.getPartialAXTree', {nodeId, fetchRelatives: false}, session);
      report.ax = nodes; validateAx(nodes); return {nodes: nodes.length};
    });
    await check('browser_trusted_outside_backspace', async () => {
      if (!fid) throw new Error('host startup failed');
      const beforeText = await cdp.evaluate(session, `(() => {
        const field = document.querySelector('#fusuma-a11y input[data-fid="${fid}"]');
        if (!field) throw new Error('field missing');
        field.focus(); const value = field.value;
        const outside = document.querySelector('#outside'); outside.value = 'abc'; outside.focus();
        window.__auditKey = null;
        outside.addEventListener('keydown', e => { if (e.key === 'Backspace') window.__auditKey = e.isTrusted; }, {once: true});
        return value;
      })()`);
      await cdp.call('Input.dispatchKeyEvent', {type: 'keyDown', key: 'Backspace', code: 'Backspace', windowsVirtualKeyCode: 8}, session);
      await cdp.call('Input.dispatchKeyEvent', {type: 'keyUp', key: 'Backspace', code: 'Backspace', windowsVirtualKeyCode: 8}, session);
      await sleep(300);
      const result = await cdp.evaluate(session, `(() => ({outsideValue: document.querySelector('#outside').value,
        hostAfter: document.querySelector('#fusuma-a11y input[data-fid="${fid}"]').value,
        outsideFocused: document.activeElement === document.querySelector('#outside'), trustedBackspace: window.__auditKey}))()`);
      result.hostBefore = beforeText; report.trustedKey = result; validateTrustedKey(result); return result;
    });
    await check('deadline_private_module', async () => {
      await cdp.call('Page.navigate', {url: `${web.url}/deadline/`}, session);
      let result;
      for (let i = 0; i < 200; i++) {
        result = await cdp.evaluate(session, `(() => {const e = document.querySelector('#result'); return e ? {state: e.dataset.state, text: e.textContent} : null})()`);
        if (result && result.state !== 'running') break;
        await sleep(50);
      }
      report.deadline = result; validateDeadline(result); return result;
    });
    report.browserErrors = cdp.errors;
    if (cdp.errors.length || Object.keys(report.cases).length !== 5 ||
        Object.values(report.cases).some(item => item.outcome !== 'pass')) throw new Error('one or more browser checks failed');
    report.outcome = 'pass';
  } catch (error) { report.outcome = 'fail'; report.error = String(error); }
  finally {
    if (browser) { browser.ws.close(); browser.child.kill(); }
    if (web) await new Promise(resolve => web.http.close(resolve));
    await save('browser.json', report);
  }
  if (report.outcome !== 'pass') throw new Error('browser evidence failed; see browser.json');
}

await mkdir(out, {recursive: true});
try {
  if (!process.argv[2]) throw new Error('Chromium executable path required');
  await run(process.argv[2]);
} catch (error) {
  await save('browser-failure.json', {error: String(error)});
  console.error(error);
  process.exitCode = 1;
}
