// Mirrors wide_long_crossing_span: root plus 37 children, 1-based IDs.
const grid = document.getElementById('grid');
for (let id = 1; id <= 37; id++) {
  const child = document.createElement('div');
  child.id = `c${id}`;
  grid.appendChild(child);
}
const rect = element => {
  const { x, y, width, height } = element.getBoundingClientRect();
  return [x, y, width, height];
};
const crossing = document.getElementById('c16');
const follower = document.getElementById('c35');
const steps = [];
for (const rowSpan of [2, 1, 2]) {
  crossing.style.gridRow = `span ${rowSpan}`;
  // Synchronous layout flush: each observation is made before the next edit.
  steps.push({ row_span: rowSpan, root: rect(grid), crossing: rect(crossing), follower: rect(follower) });
}
const result = document.getElementById('result');
result.textContent = JSON.stringify({ ua: navigator.userAgent, dpr: devicePixelRatio, child_count: grid.children.length, steps });
result.dataset.state = 'done';
