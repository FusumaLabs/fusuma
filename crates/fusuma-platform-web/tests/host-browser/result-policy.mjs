// Result classification for the real-host fixture. A skip is only an explicit
// availability result; lost devices, host failures and timeouts must fail.
export class Unavailable extends Error {}

export function gpuAvailability(probe) {
  if (!probe.requested) throw new Error('device-loss test requires ?capture-gpu=1');
  if (probe.forcedCpu) throw new Error('device-loss test cannot use ?renderer=cpu');
  if (!Number.isInteger(probe.adapterCalls) || !Number.isInteger(probe.nullAdapters) ||
      !Number.isInteger(probe.deviceCalls) || probe.adapterCalls < 0 || probe.nullAdapters < 0 ||
      probe.deviceCalls < 0 || probe.nullAdapters > probe.adapterCalls)
    throw new Error('inconsistent WebGPU probe counts');
  if (!probe.hasGpu) {
    if (probe.renderer !== 'sumie' || probe.adapterCalls !== 0 || probe.deviceCalls !== 0 || probe.deviceCaptured)
      throw new Error('GPU unavailable but probe or renderer reports GPU activity');
    throw new Unavailable('navigator.gpu is unavailable; real device loss not tested');
  }
  if (!probe.hooksInstalled) throw new Error(`WebGPU interception unavailable: ${probe.hookError || 'missing hook'}`);
  if (probe.errors.length) throw new Error(`WebGPU initialization threw: ${probe.errors.join('; ')}`);
  if (probe.adapterCalls > 1 || probe.deviceCalls > 1)
    throw new Error('multiple WebGPU requests make host device ownership ambiguous');
  if (probe.adapterCalls > 0 && probe.nullAdapters === probe.adapterCalls) {
    if (probe.renderer !== 'sumie' || probe.deviceCalls !== 0 || probe.deviceCaptured)
      throw new Error('no adapter but probe or renderer reports GPU device activity');
    throw new Unavailable('requestAdapter returned null; real device loss not tested');
  }
  if (probe.adapterCalls === 0) throw new Error('host did not request a WebGPU adapter; is the GPU feature built?');
  if (probe.renderer !== 'sumie-gpu') throw new Error(`WebGPU adapter available but host started ${probe.renderer}`);
  // This actual host currently requests exactly one adapter and one device.
  // More requests make it ambiguous whether the captured device is the host's.
  if (probe.adapterCalls !== 1 || probe.nullAdapters !== 0 || probe.deviceCalls !== 1 || !probe.deviceCaptured)
    throw new Error('host GPU device identity is ambiguous or was not captured');
}

export function outcome(error) {
  return error instanceof Unavailable ? 'skip' : 'fail';
}

// A partly executed suite or an unexpected status can never become a pass.
export function suiteOutcome(steps, expectedCount, aborted = false) {
  if (aborted || !Number.isInteger(expectedCount) || expectedCount <= 0 || steps.length !== expectedCount)
    return 'fail';
  if (steps.some(step => !['pass', 'fail', 'skip'].includes(step?.outcome))) return 'fail';
  if (steps.some(step => step.outcome === 'fail')) return 'fail';
  return steps.some(step => step.outcome === 'skip') ? 'incomplete' : 'pass';
}

export function verifyTabTransition(previousFid, activeFid, inOverlay) {
  if (!previousFid || !activeFid || activeFid === previousFid || !inOverlay)
    throw new Error('Tab did not move from the starting field to a different semantic control');
}

export function verifyOutsideKey({beforeText, afterText, prevented, outsideFocused}) {
  if (prevented || !outsideFocused || beforeText !== afterText)
    throw new Error('outside keyboard event was consumed, moved focus, or edited the host');
}

export function verifyRedraw({beforeFrame, afterFrame, outsideFocused}) {
  if (!Number.isSafeInteger(beforeFrame) || !Number.isSafeInteger(afterFrame) ||
      afterFrame <= beforeFrame || !outsideFocused)
    throw new Error('outside focus check lacks a completed new host frame or focus was stolen');
}

export function verifyRefocus({targetFid, activeFid, pointerHandled}) {
  if (!targetFid || activeFid !== targetFid || !pointerHandled)
    throw new Error('pointer or touch did not focus the intended semantic field');
}

export async function stableFrames({read, now, sleep, quietMs = 250, timeoutMs = 3000}) {
  const deadline = now() + timeoutMs;
  let previous = read();
  while (now() < deadline) {
    await sleep(quietMs);
    const next = read();
    if (next === previous) return next;
    previous = next;
  }
  throw new Error('host never became idle enough to measure retired event ownership');
}
