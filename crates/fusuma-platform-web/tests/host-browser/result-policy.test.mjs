import test from 'node:test';
import assert from 'node:assert/strict';
import {Unavailable, gpuAvailability, outcome, stableFrames, suiteOutcome,
  verifyTabTransition, verifyOutsideKey, verifyRedraw, verifyRefocus} from './result-policy.mjs';

const good = () => ({requested: true, forcedCpu: false, hasGpu: true,
  hooksInstalled: true, hookError: '', errors: [], adapterCalls: 1, nullAdapters: 0,
  deviceCalls: 1, deviceCaptured: true, renderer: 'sumie-gpu'});
function classified(f) { try { f(); return 'pass'; } catch (e) { return outcome(e); } }

test('only explicit lack of GPU or a genuinely null adapter can skip', () => {
  assert.equal(classified(() => gpuAvailability({...good(), hasGpu: false, renderer: 'sumie',
    adapterCalls: 0, deviceCalls: 0, deviceCaptured: false})), 'skip');
  assert.equal(classified(() => gpuAvailability({...good(), adapterCalls: 1, nullAdapters: 1,
    renderer: 'sumie', deviceCalls: 0, deviceCaptured: false})), 'skip');
  assert.equal(classified(() => gpuAvailability(good())), 'pass');
  assert.equal(classified(() => { throw new Unavailable('touch unavailable'); }), 'skip');
});

test('configuration, fallback, hook, startup and device failures never skip', () => {
  for (const patch of [
    {requested: false}, {forcedCpu: true},
    {hasGpu: false, renderer: 'sumie-gpu'}, {hasGpu: false, renderer: 'sumie'},
    {adapterCalls: 1, nullAdapters: 1, renderer: 'sumie'},
    {hooksInstalled: false, hookError: 'interceptor missing'},
    {errors: ['requestAdapter rejected']}, {errors: ['requestDevice rejected']},
    {adapterCalls: 0}, {adapterCalls: -1}, {nullAdapters: 2},
    {adapterCalls: 2}, {deviceCalls: 2},
    {adapterCalls: 2, nullAdapters: 2, deviceCalls: 0, deviceCaptured: false, renderer: 'sumie'},
    {renderer: 'sumie'}, {deviceCalls: 0}, {deviceCaptured: false},
    {adapterCalls: 1, nullAdapters: 1, renderer: 'sumie-gpu'},
  ]) {
    assert.equal(classified(() => gpuAvailability({...good(), ...patch})), 'fail', JSON.stringify(patch));
  }
  assert.equal(outcome(new Error('device lost promise timeout')), 'fail');
  assert.equal(outcome(new Error('retired canvas scheduled frame')), 'fail');
});

test('suite never masks failed, skipped, missing or aborted checks', () => {
  const pass = {outcome: 'pass'};
  assert.equal(suiteOutcome([pass, pass], 2), 'pass');
  assert.equal(suiteOutcome([pass, {outcome: 'fail'}], 2), 'fail');
  assert.equal(suiteOutcome([pass, {outcome: 'skip'}], 2), 'incomplete');
  assert.equal(suiteOutcome([pass, {outcome: 'mystery'}], 2), 'fail');
  assert.equal(suiteOutcome([pass], 2), 'fail');
  assert.equal(suiteOutcome([], 0), 'fail');
  assert.equal(suiteOutcome([pass], 1, true), 'fail');
});

test('focus and event checks reject unchanged targets, unrelated focus and missing frames', () => {
  verifyTabTransition('10', '11', true);
  for (const args of [['10', '10', true], ['10', '11', false], [null, '11', true], ['10', null, true]])
    assert.throws(() => verifyTabTransition(...args));
  const outside = {beforeText: 'abc', afterText: 'abc', prevented: false, outsideFocused: true};
  verifyOutsideKey(outside);
  for (const patch of [{prevented: true}, {outsideFocused: false}, {afterText: 'ab'}])
    assert.throws(() => verifyOutsideKey({...outside, ...patch}));
  const redraw = {beforeFrame: 10, afterFrame: 11, outsideFocused: true};
  verifyRedraw(redraw);
  for (const patch of [{afterFrame: 10}, {afterFrame: NaN}, {outsideFocused: false}])
    assert.throws(() => verifyRedraw({...redraw, ...patch}));
  const refocus = {targetFid: '10', activeFid: '10', pointerHandled: true};
  verifyRefocus(refocus);
  for (const patch of [{targetFid: null}, {activeFid: '11'}, {pointerHandled: false}])
    assert.throws(() => verifyRefocus({...refocus, ...patch}));
});

test('idle detector succeeds only after an unchanged sample', async () => {
  let time = 0;
  const values = [1, 2, 3, 3];
  assert.equal(await stableFrames({read: () => values.shift(), now: () => time,
    sleep: async ms => { time += ms; }, quietMs: 5, timeoutMs: 100}), 3);
});

test('permanently changing frame count is a failure, never skip', async () => {
  let time = 0;
  let count = 0;
  let error;
  try { await stableFrames({read: () => count++, now: () => time,
    sleep: async ms => { time += ms; }, quietMs: 5, timeoutMs: 20}); }
  catch (e) { error = e; }
  assert.match(error?.message ?? '', /never became idle/);
  assert.equal(outcome(error), 'fail');
});
