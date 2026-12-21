// Pure checks shared by the remote browser runner and its source-only tests.
export const CPU_STEPS = [
  'CPU host ready', 'semantic text inputs have durable names', 'semantic input focus',
  'synthetic semantic composition routed once', 'synthetic hidden textarea composition commits once',
  'canvas owns navigation keys', 'canvas pointer refocuses field after outside focus',
  'touch dispatch refocuses field after outside focus', 'outside input keeps edit keys',
  'outside input keeps focus after redraw',
];

export function validateCpu(report) {
  if (report?.outcome !== 'pass' || report.aborted !== false || !Array.isArray(report.steps) ||
      report.steps.length !== CPU_STEPS.length || report.steps.some((step, index) =>
        step?.name !== CPU_STEPS[index] || step.outcome !== 'pass'))
    throw new Error('CPU host suite failed, skipped, aborted or did not return every expected check');
  const ready = report.steps[0].detail;
  if (ready?.renderer !== 'sumie' || !/^\d+$/.test(ready.textFieldFid || ''))
    throw new Error('CPU suite did not identify a real CPU host and numeric field');
  return ready.textFieldFid;
}

export function validateAx(nodes) {
  if (!Array.isArray(nodes) || !nodes.some(node => !node.ignored &&
      node.role?.value === 'textbox' && typeof node.name?.value === 'string' && node.name.value.trim()))
    throw new Error('Chromium AX tree lacks a named, exposed textbox for the selected field');
}

export function validateTrustedKey(result) {
  if (result?.outsideValue !== 'ab' || result.hostBefore !== result.hostAfter ||
      result.outsideFocused !== true || result.trustedBackspace !== true)
    throw new Error('browser-injected Backspace did not stay in the outside input');
}

export function validateDeadline(result) {
  if (result?.state !== 'pass' || typeof result.text !== 'string' || !result.text.startsWith('PASS:'))
    throw new Error('private deadline browser fixture did not pass');
}
