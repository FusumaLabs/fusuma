import test from 'node:test';
import assert from 'node:assert/strict';
import {CPU_STEPS, validateCpu, validateAx, validateTrustedKey, validateDeadline} from './remote-policy.mjs';
import {Protocol} from './remote-cdp.mjs';

const goodCpu = () => ({outcome: 'pass', aborted: false, steps: CPU_STEPS.map(name => ({name, outcome: 'pass'}))});

test('every ordered host case and the CPU renderer are required', () => {
  const good = goodCpu();
  good.steps[0].detail = {renderer: 'sumie', textFieldFid: '23'};
  assert.equal(validateCpu(good), '23');
  for (const change of [r => r.steps.pop(), r => {r.steps[2].outcome = 'skip';},
    r => {r.steps[2].outcome = 'fail';}, r => {r.steps[2].name = 'wrong';},
    r => {r.aborted = true;}, r => {r.steps[0].detail.renderer = 'sumie-gpu';}]) {
    const r = structuredClone(good); change(r); assert.throws(() => validateCpu(r));
  }
});
test('CDP transport correlates requests and rejects protocol errors and closed connections', async () => {
  class Socket extends EventTarget {
    sent = [];
    send(data) { this.sent.push(JSON.parse(data)); }
    receive(value) { this.dispatchEvent(new MessageEvent('message', {data: JSON.stringify(value)})); }
  }
  const ws = new Socket(); const cdp = new Protocol(ws);
  const first = cdp.call('Page.enable', {}, 'session');
  const second = cdp.call('Runtime.enable', {}, 'session');
  assert.equal(ws.sent[0].sessionId, 'session');
  ws.receive({id: ws.sent[1].id, result: {second: true}});
  ws.receive({id: ws.sent[0].id, result: {first: true}});
  assert.deepEqual(await first, {first: true});
  assert.deepEqual(await second, {second: true});
  const error = cdp.call('Bad.method');
  ws.receive({id: ws.sent.at(-1).id, error: {message: 'bad method'}});
  await assert.rejects(error, /bad method/);
  const evaluated = cdp.evaluate('session', '1');
  ws.receive({id: ws.sent.at(-1).id, result: {exceptionDetails: {text: 'bad expression'}}});
  await assert.rejects(evaluated, /bad expression/);
  ws.receive({method: 'Runtime.consoleAPICalled', params: {type: 'error', args: [{value: 'console failure'}]}});
  assert.deepEqual(cdp.errors, ['console failure']);
  const pending = cdp.call('Page.navigate');
  ws.dispatchEvent(new Event('close'));
  await assert.rejects(pending, /connection closed/);
  await assert.rejects(cdp.call('Never.replies', {}, undefined, 5), /timeout/);
});
test('AX, trusted key and deadline checks reject missing evidence', () => {
  validateAx([{ignored: false, role: {value: 'textbox'}, name: {value: 'Name'}}]);
  for (const nodes of [[], [{ignored: true, role: {value: 'textbox'}, name: {value: 'Name'}}],
    [{ignored: false, role: {value: 'textbox'}, name: {value: ''}}]]) assert.throws(() => validateAx(nodes));
  const good = {outsideValue: 'ab', hostBefore: 'Hello', hostAfter: 'Hello', outsideFocused: true, trustedBackspace: true};
  validateTrustedKey(good);
  for (const patch of [{outsideValue: 'abc'}, {hostAfter: 'Hell'}, {outsideFocused: false}, {trustedBackspace: false}])
    assert.throws(() => validateTrustedKey({...good, ...patch}));
  validateDeadline({state: 'pass', text: 'PASS: callback retired'});
  assert.throws(() => validateDeadline({state: 'running', text: 'PASS: callback retired'}));
  assert.throws(() => validateDeadline({state: 'pass', text: 'failure'}));
});
