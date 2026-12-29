// Oracle seed 42, case 17849; all widths in CSS pixels, with no device scaling.
const grid = document.getElementById('grid');
const result = document.getElementById('result');
const rects = Array.from(grid.children, child => {
  const { x, y, width, height } = child.getBoundingClientRect();
  return { x, y, width, height };
});
result.textContent = JSON.stringify({
  ua: navigator.userAgent,
  devicePixelRatio,
  tracks: getComputedStyle(grid).gridTemplateColumns,
  rects,
});
result.dataset.state = 'done';
