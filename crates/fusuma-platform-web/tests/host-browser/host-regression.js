// An actual fusuma-showcase-web host, not a reconstruction of its event handlers.
// This harness is deliberately served only for testing. Synthetic input tests
// browser routing and the app's state, not trusted keyboard input or OS IMEs.
import {Unavailable, gpuAvailability, outcome, stableFrames, suiteOutcome,
  verifyTabTransition, verifyOutsideKey, verifyRedraw, verifyRefocus} from './result-policy.mjs';

const status = document.querySelector('#status');
const results = [];
let capturedDevice = null;
let testFid = null;
let trace = null;
let suiteRunning = false;
let suiteTainted = false;
const traceTypes = ['focusin', 'focusout', 'keydown', 'beforeinput', 'input',
  'compositionstart', 'compositionupdate', 'compositionend', 'touchstart', 'touchend'];
function targetName(target) {
  if (!(target instanceof Element)) return String(target?.nodeName ?? 'unknown');
  return {tag: target.tagName, id: target.id, fid: target.getAttribute('data-fid')};
}
function traceEvent(event) {
  const log = trace;
  if (!log || log.events.length >= 256) {
    if (log) log.truncated = true;
    return;
  }
  // Avoid recording text typed by the user; the owner checks the UI directly.
  const entry = {
    type: event.type,
    target: targetName(event.target),
    isTrusted: event.isTrusted,
    isComposing: 'isComposing' in event ? event.isComposing : null,
    key: ['Tab', 'Backspace', 'Delete', 'Enter', 'Escape', 'Process', 'Unidentified',
      'ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(event.key) ? event.key : null,
    inputType: event.inputType ?? null,
    dataLength: typeof event.data === 'string' ? event.data.length : null,
    cancelable: event.cancelable,
    defaultPrevented: null,
  };
  log.events.push(entry);
  // At capture time the real host has not seen the event yet. Read the final
  // cancellation state after all synchronous target and bubbling listeners.
  queueMicrotask(() => { entry.defaultPrevented = event.defaultPrevented; });
}

// The loss scenario instruments only this fixture page before importing the
// host; it returns the real adapter/device. Classify no API/null adapter as
// unavailable, but never silently skip a broken hook or failed initialization.
const params = new URLSearchParams(location.search);
const gpuProbe = {requested: params.has('capture-gpu'), forcedCpu: params.get('renderer') === 'cpu',
  hasGpu: !!navigator.gpu, hooksInstalled: false, hookError: '', errors: [],
  adapterCalls: 0, nullAdapters: 0, deviceCalls: 0};
if (gpuProbe.requested && gpuProbe.hasGpu) {
  let gpuProto, adapterProto, oldAdapter, oldDevice;
  try {
    gpuProto = Object.getPrototypeOf(navigator.gpu);
    adapterProto = globalThis.GPUAdapter?.prototype;
    oldAdapter = gpuProto?.requestAdapter;
    oldDevice = adapterProto?.requestDevice;
    if (typeof oldAdapter !== 'function' || typeof oldDevice !== 'function') {
      throw new Error('native requestAdapter/requestDevice prototype is unavailable');
    }
    const requestAdapter = async function (...args) {
      gpuProbe.adapterCalls++;
      try {
        const adapter = await oldAdapter.apply(this, args);
        if (adapter === null) gpuProbe.nullAdapters++;
        return adapter;
      } catch (error) {
        gpuProbe.errors.push(`requestAdapter: ${error}`);
        throw error;
      }
    };
    const requestDevice = async function (...args) {
      gpuProbe.deviceCalls++;
      try {
        const device = await oldDevice.apply(this, args);
        capturedDevice = device;
        return device;
      } catch (error) {
        gpuProbe.errors.push(`requestDevice: ${error}`);
        throw error;
      }
    };
    gpuProto.requestAdapter = requestAdapter;
    adapterProto.requestDevice = requestDevice;
    if (gpuProto.requestAdapter !== requestAdapter || adapterProto.requestDevice !== requestDevice) {
      throw new Error('WebGPU interception did not install');
    }
    gpuProbe.hooksInstalled = true;
  } catch (error) {
    gpuProbe.hookError = String(error);
    // Avoid leaving a partially installed test hook.
    try { if (gpuProto && oldAdapter) gpuProto.requestAdapter = oldAdapter; } catch { /* already immutable */ }
    try { if (adapterProto && oldDevice) adapterProto.requestDevice = oldDevice; } catch { /* already immutable */ }
  }
}

const tick = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
const delay = ms => new Promise(resolve => setTimeout(resolve, ms));
async function until(description, predicate, timeout = 10000) {
  const end = performance.now() + timeout;
  while (performance.now() < end) {
    if (predicate()) return;
    await new Promise(resolve => setTimeout(resolve, 25));
  }
  throw new Error(`timeout waiting for ${description}`);
}
function assert(condition, message) {
  if (!condition) throw new Error(message);
}
function requireAvailable(condition, message) {
  if (!condition) throw new Unavailable(message);
}
async function check(name, run) {
  try {
    const detail = await run();
    const item = { name, outcome: 'pass', detail: detail ?? '' };
    results.push(item);
    return item;
  } catch (error) {
    const item = { name, outcome: outcome(error), detail: String(error) };
    results.push(item);
    return item;
  }
}
function field() {
  assert(testFid !== null, 'call hostAudit.ready() on a fresh Text page first');
  const found = document.querySelector(`#fusuma-a11y input[data-fid="${testFid}"]:not([disabled])`);
  assert(found, `Text-page semantic input ${testFid} disappeared`);
  return found;
}
function fieldCenter(target) {
  const bounds = target.getBoundingClientRect();
  const canvas = document.querySelector('#fusuma').getBoundingClientRect();
  assert(bounds.width > 0 && bounds.height > 0, 'semantic field has no usable bounds');
  const x = bounds.left + bounds.width / 2;
  const y = bounds.top + bounds.height / 2;
  assert(x >= canvas.left && x < canvas.right && y >= canvas.top && y < canvas.bottom,
    'Text-page field center is outside the visible canvas; use a larger viewport');
  return {x, y};
}
async function endOfAppField(target) {
  target.focus();
  await tick();
  const end = new KeyboardEvent('keydown', {key: 'End', bubbles: true, cancelable: true});
  target.dispatchEvent(end);
  assert(end.defaultPrevented, 'host did not receive End');
  await tick();
}
async function focusOtherControl(target) {
  const other = [...document.querySelectorAll('#fusuma-a11y [data-fid]')].find(el =>
    el !== target && el.tagName === 'BUTTON' && !el.disabled && !el.closest('[inert]'));
  assert(other, 'fixture needs a second enabled semantic control');
  other.focus();
  await tick();
  assert(document.activeElement === other, 'could not focus a different host control');
  return other;
}
async function assertOnce(target, before, addition, expectedFocus = target) {
  await until('semantic field composition commit', () => target.value !== before);
  const expected = before + addition;
  assert(target.value === expected, `wrong initial commit count/value: ${target.value}`);
  // Wait beyond the first observed update to catch delayed re-insertion and
  // verify that the very same semantic field stays the active control.
  await delay(250);
  await tick();
  assert(target.value === expected, `commit did not remain exactly once: ${target.value}`);
  assert(field() === target, 'semantic input was replaced instead of patched');
  assert(document.activeElement === expectedFocus, 'input-method control lost focus on commit');
}
async function runOrdered(name, cases, perCaseMs) {
  if (suiteRunning || suiteTainted) throw new Error('suite busy or timed out; reload before running again');
  suiteRunning = true;
  const steps = [];
  let aborted = false;
  try {
    for (const [label, run, setup] of cases) {
      let timer;
      const timed = await Promise.race([
        Promise.resolve().then(run).then(item => ({item}), error => ({error})),
        new Promise(resolve => { timer = setTimeout(() => resolve({timeout: true}), perCaseMs); }),
      ]);
      clearTimeout(timer);
      let item = timed.item;
      if (timed.timeout) {
        suiteTainted = true;
        aborted = true;
        item = {name: label, outcome: 'fail', detail: 'deadline exceeded; reload before further tests'};
        results.push(item);
      } else if (timed.error) {
        item = {name: label, outcome: 'fail', detail: String(timed.error)};
        results.push(item);
      }
      if (!item || typeof item.outcome !== 'string') {
        item = {name: label, outcome: 'fail', detail: 'missing or malformed check result'};
        results.push(item);
      }
      steps.push(item);
      if (aborted || (setup && item.outcome !== 'pass')) { aborted = true; break; }
    }
    return {name, outcome: suiteOutcome(steps, cases.length, aborted), aborted, steps,
      scope: 'DOM and untrusted synthetic input only; OS IME, physical input and screen reader remain separate'};
  } finally {
    suiteRunning = false;
  }
}
function frameCount(canvas) {
  const raw = canvas.getAttribute('data-frames');
  assert(raw !== null && /^\d+$/.test(raw), 'valid ?stats frame counter is required');
  return Number(raw);
}

const audit = {
  results,
  runCpuSuite() {
    return runOrdered('real host CPU synthetic/DOM suite', [
      ['CPU host ready', () => check('CPU host ready', async () => {
        assert(params.get('renderer') === 'cpu', 'CPU suite requires ?renderer=cpu');
        const info = await audit.ready();
        assert(info.renderer === 'sumie', `CPU suite started ${info.renderer}`);
        return info;
      }), true],
      ['semantic names', () => audit.semanticNames()],
      ['semantic focus', () => audit.semanticFocus()],
      ['overlay composition', () => audit.composition()],
      ['textarea composition', () => audit.textareaComposition()],
      ['canvas keyboard', () => audit.canvasKeyboard()],
      ['pointer refocus', () => audit.pointerRefocus()],
      ['touch refocus', () => audit.touchRefocus()],
      ['outside keyboard', () => audit.externalKeyboard()],
      ['outside focus', () => audit.externalFocus()],
    ], 15000);
  },
  runGpuSuite() {
    return runOrdered('real WebGPU device loss suite', [
      ['GPU host ready', () => check('GPU host ready', () => audit.ready()), true],
      ['GPU loss and retired canvas', () => audit.gpuFallback()],
    ], 40000);
  },
  startTrace() {
    if (trace) throw new Error('trace already running');
    trace = {events: [], truncated: false};
    for (const type of traceTypes) document.addEventListener(type, traceEvent, true);
    return 'recording event types and trust flags; no typed text';
  },
  async stopTrace() {
    if (!trace) throw new Error('no active trace');
    for (const type of traceTypes) document.removeEventListener(type, traceEvent, true);
    await Promise.resolve();
    const result = trace;
    trace = null;
    return result;
  },
  async ready() {
    assert(new URLSearchParams(location.search).get('page') === 'Text', 'fixture requires ?page=Text on a fresh page');
    await until('gallery host and Text-page field with initial Hello value', () =>
      document.querySelector('#fusuma[data-renderer]') &&
      document.querySelector('#fusuma-input') &&
      (testFid !== null || [...document.querySelectorAll('#fusuma-a11y input:not([disabled])')]
        .some(input => input.value === 'Hello')));
    if (testFid === null) {
      // The expanded sidebar also has a text field. The Text page initializes
      // its controlled fields to Hello; capture one stable widget id now, not
      // the first input in the entire semantic tree.
      const target = [...document.querySelectorAll('#fusuma-a11y input:not([disabled])')]
        .find(input => input.value === 'Hello');
      const fid = target?.getAttribute('data-fid');
      assert(fid && /^\d+$/.test(fid), 'Text-page field has no numeric stable widget id');
      testFid = fid;
    }
    await tick();
    return {renderer: document.querySelector('#fusuma').dataset.renderer, textFieldFid: testFid};
  },
  async semanticNames() {
    return check('semantic text inputs have durable names', async () => {
      const fields = [...document.querySelectorAll('#fusuma-a11y input:not([disabled])')];
      assert(fields.length > 0, 'no enabled semantic input on selected gallery page');
      const missing = fields.filter(input => {
        const aria = input.getAttribute('aria-label')?.trim();
        const references = (input.getAttribute('aria-labelledby') ?? '').trim().split(/\s+/).filter(Boolean);
        const labelled = references.some(id => document.getElementById(id)?.textContent?.trim());
        const labels = [...(input.labels ?? [])].some(label => label.textContent?.trim());
        // Placeholder is a hint, not a durable label once the user types.
        return !(aria || labelled || labels || input.getAttribute('title')?.trim());
      });
      assert(missing.length === 0, `unnamed semantic field ids: ${missing.map(el => el.getAttribute('data-fid')).join(', ')}`);
      return `${fields.length} enabled semantic inputs named in DOM; not a screen-reader test`;
    });
  },
  async semanticFocus() {
    return check('semantic input focus', async () => {
      const target = field();
      target.focus();
      await tick();
      assert(document.activeElement === target, 'semantic field lost browser focus');
      assert(target.getAttribute('data-fid'), 'semantic input has no widget id');
      return {id: target.getAttribute('data-fid'), value: target.value};
    });
  },
  async composition() {
    return check('synthetic semantic composition routed once', async () => {
      const target = field();
      // The gallery's Text page starts with "Hello". Move the Fusuma cursor,
      // not merely the DOM input selection, before sending composition.
      await endOfAppField(target);
      const before = target.value;
      target.dispatchEvent(new CompositionEvent('compositionstart', {bubbles: true, data: ''}));
      target.dispatchEvent(new CompositionEvent('compositionupdate', {bubbles: true, data: 'かな'}));
      const preedit = new InputEvent('beforeinput', {bubbles: true, cancelable: true,
        inputType: 'insertCompositionText', data: 'かな', isComposing: true});
      target.dispatchEvent(preedit);
      assert(preedit.defaultPrevented, 'semantic beforeinput was not routed to the host');
      await tick();
      assert(target.value === before, `composition prematurely committed: ${target.value}`);
      target.dispatchEvent(new CompositionEvent('compositionend', {bubbles: true, data: 'かな'}));
      await assertOnce(target, before, 'かな');
      return 'synthetic semantic composition; no trailing insertText; native IME unverified';
    });
  },
  async compositionTrailingInput() {
    return check('synthetic semantic end then insertText commits once', async () => {
      const target = field();
      await endOfAppField(target);
      const before = target.value;
      target.dispatchEvent(new CompositionEvent('compositionstart', {bubbles: true, data: ''}));
      target.dispatchEvent(new CompositionEvent('compositionupdate', {bubbles: true, data: 'かな'}));
      target.dispatchEvent(new CompositionEvent('compositionend', {bubbles: true, data: 'かな'}));
      const tail = new InputEvent('beforeinput', {bubbles: true, cancelable: true,
        inputType: 'insertText', data: 'かな', isComposing: false});
      target.dispatchEvent(tail);
      assert(tail.defaultPrevented, 'semantic trailing beforeinput was not routed');
      await assertOnce(target, before, 'かな');
      return 'synthetic stress ordering only; inspect real OS event sequence separately';
    });
  },
  async textareaComposition() {
    return check('synthetic hidden textarea composition commits once', async () => {
      const target = field();
      await endOfAppField(target);
      const before = target.value;
      const area = document.querySelector('#fusuma-input');
      area.focus();
      assert(document.activeElement === area, 'hidden input-method textarea did not focus');
      area.dispatchEvent(new CompositionEvent('compositionstart', {bubbles: true, data: ''}));
      area.value = 'かな';
      area.dispatchEvent(new CompositionEvent('compositionupdate', {bubbles: true, data: 'かな'}));
      area.dispatchEvent(new InputEvent('input', {bubbles: true, inputType: 'insertCompositionText',
        data: 'かな', isComposing: true}));
      await tick();
      assert(target.value === before, `textarea composition prematurely committed: ${target.value}`);
      area.dispatchEvent(new CompositionEvent('compositionend', {bubbles: true, data: 'かな'}));
      // Some browser paths deliver a subsequent input with an empty buffer. An
      // untrusted event never performs the browser's native value mutation.
      assert(area.value === '', 'host did not clear textarea on composition end');
      area.dispatchEvent(new InputEvent('input', {bubbles: true, inputType: 'insertText', data: 'かな'}));
      await assertOnce(target, before, 'かな', area);
      return 'synthetic textarea composition and empty-buffer input only; OS behavior unverified';
    });
  },
  async externalFocus() {
    return check('outside input keeps focus after redraw', async () => {
      const target = field();
      target.focus();
      await tick();
      const canvas = document.querySelector('#fusuma');
      const before = frameCount(canvas);
      const outside = document.querySelector('#outside');
      outside.focus();
      assert(document.activeElement === outside, 'outside field could not be focused');
      window.dispatchEvent(new Event('resize'));
      await until('host frame after resize', () => frameCount(canvas) > before);
      verifyRedraw({beforeFrame: before, afterFrame: frameCount(canvas),
        outsideFocused: document.activeElement === outside});
    });
  },
  async canvasKeyboard() {
    return check('canvas owns navigation keys', async () => {
      const target = field();
      target.focus();
      await tick();
      assert(document.activeElement === target, 'could not establish starting Text field focus');
      const canvas = document.querySelector('#fusuma');
      canvas.focus();
      assert(document.activeElement === canvas, 'canvas did not focus');
      const event = new KeyboardEvent('keydown', {key: 'Tab', bubbles: true, cancelable: true});
      canvas.dispatchEvent(event);
      assert(event.defaultPrevented, 'host did not handle canvas Tab');
      await tick();
      const active = document.activeElement;
      const fid = active?.getAttribute('data-fid');
      verifyTabTransition(target.getAttribute('data-fid'), fid, document.querySelector('#fusuma-a11y').contains(active));
      return 'synthetic keyboard dispatch; separately verify trusted Tab';
    });
  },
  async pointerRefocus() {
    return check('canvas pointer refocuses field after outside focus', async () => {
      const target = field();
      const {x, y} = fieldCenter(target);
      await focusOtherControl(target);
      const outside = document.querySelector('#outside');
      outside.focus();
      const canvas = document.querySelector('#fusuma');
      const down = new MouseEvent('mousedown', {bubbles: true, cancelable: true, button: 0, clientX: x, clientY: y});
      canvas.dispatchEvent(down);
      assert(down.defaultPrevented, 'host did not claim pointer down');
      canvas.dispatchEvent(new MouseEvent('mouseup', {bubbles: true, cancelable: true, button: 0, clientX: x, clientY: y}));
      await until('pointer-focused target field', () => document.activeElement === target);
      verifyRefocus({targetFid: target.getAttribute('data-fid'),
        activeFid: document.activeElement?.getAttribute('data-fid'), pointerHandled: down.defaultPrevented});
      return 'synthetic pointer; separately verify physical pointer';
    });
  },
  async touchRefocus() {
    return check('touch dispatch refocuses field after outside focus', async () => {
      requireAvailable(typeof Touch === 'function' && typeof TouchEvent === 'function', 'Touch/TouchEvent constructors unavailable');
      const target = field();
      const {x, y} = fieldCenter(target);
      await focusOtherControl(target);
      const canvas = document.querySelector('#fusuma');
      document.querySelector('#outside').focus();
      const touch = new Touch({identifier: 1, target: canvas, clientX: x, clientY: y});
      const down = new TouchEvent('touchstart', {bubbles: true, cancelable: true, touches: [touch], changedTouches: [touch]});
      canvas.dispatchEvent(down);
      assert(down.defaultPrevented, 'host did not claim touch start');
      canvas.dispatchEvent(new TouchEvent('touchend', {bubbles: true, cancelable: true, touches: [], changedTouches: [touch]}));
      await until('touch-focused target field', () => document.activeElement === target);
      verifyRefocus({targetFid: target.getAttribute('data-fid'),
        activeFid: document.activeElement?.getAttribute('data-fid'), pointerHandled: down.defaultPrevented});
      return 'synthetic touch; separately verify a physical touchscreen';
    });
  },
  async externalKeyboard() {
    return check('outside input keeps edit keys', async () => {
      const target = field();
      target.focus();
      await tick();
      const before = target.value;
      const outside = document.querySelector('#outside');
      outside.focus();
      assert(document.activeElement === outside, 'outside field could not be focused');
      const event = new KeyboardEvent('keydown', {key: 'Backspace', bubbles: true, cancelable: true});
      outside.dispatchEvent(event);
      await delay(250);
      verifyOutsideKey({beforeText: before, afterText: target.value,
        prevented: event.defaultPrevented, outsideFocused: document.activeElement === outside});
      return 'synthetic keyboard dispatch; separately verify trusted typing';
    });
  },
  async gpuFallback() {
    return check('real device loss preserves focus and retires pointer listener', async () => {
      const old = document.querySelector('#fusuma');
      gpuAvailability({...gpuProbe, renderer: old.dataset.renderer, deviceCaptured: !!capturedDevice});
      old.focus();
      assert(document.activeElement === old, 'canvas did not focus before loss');
      let loss = null;
      capturedDevice.lost.then(info => { loss = info; });
      capturedDevice.destroy();
      await until('real WebGPU lost promise', () => loss !== null);
      assert(loss.reason === 'destroyed', `unexpected GPUDevice.lost reason: ${loss.reason}`);
      // A lost idle device is noticed on the next host frame. Ask for frames by
      // delivering real host mouse-move events until the device loss resolves.
      await until('replacement CPU canvas', () => {
        const canvas = document.querySelector('#fusuma');
        if (canvas !== old && canvas?.dataset.renderer === 'sumie') return true;
        old.dispatchEvent(new MouseEvent('mousemove', {bubbles: true, clientX: 2, clientY: 2}));
        return false;
      });
      const replacement = document.querySelector('#fusuma');
      assert(!old.isConnected && replacement.isConnected, 'old canvas was not replaced in the live document');
      assert(document.activeElement === replacement, 'replacement canvas did not preserve focus');
      const count = await stableFrames({read: () => frameCount(replacement),
        now: () => performance.now(), sleep: delay});
      const event = type => new MouseEvent(type, {bubbles: true, cancelable: true, button: 0, clientX: 2, clientY: 2});
      old.dispatchEvent(event('mousemove'));
      const retired = event('mousedown');
      old.dispatchEvent(retired);
      old.dispatchEvent(event('mouseup'));
      assert(!retired.defaultPrevented, 'retired canvas still handles a pointer down');
      await delay(400);
      assert(document.activeElement === replacement, 'retired canvas changed browser focus');
      assert(frameCount(replacement) === count, 'retired canvas scheduled a frame (or an unrelated wake occurred)');
      const live = event('mousedown');
      replacement.dispatchEvent(live);
      assert(live.defaultPrevented, 'replacement canvas did not handle pointer down');
      await until('replacement canvas frame after input', () => frameCount(replacement) > count);
      replacement.dispatchEvent(event('mouseup'));
      return {lossReason: loss.reason, oldCanvas: 'detached and inert', replacement: 'focused and handles input',
        evidence: 'real GPUDevice.destroy(); synthetic pointer events; stable frame counter'};
    });
  },
};
window.hostAudit = audit;
try {
  // Serve the repository root and first build the ordinary gallery web package.
  const {default: init} = await import('/examples/showcase-web/pkg/fusuma_showcase_web.js');
  await init();
  status.textContent = 'Host started; run hostAudit.ready() in DevTools';
} catch (error) {
  status.textContent = `Host failed to start: ${error}`;
  throw error;
}
