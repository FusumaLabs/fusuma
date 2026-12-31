// Computed tracks and border widths, in unscaled CSS pixels.
const cases = ['separate', 'spanning', 'auto-separate', 'auto-multi', 'auto-flex-span', 'auto-nonflex-span'].map(id => {
  const grid = document.getElementById(id);
  return {
    id,
    width: grid.getBoundingClientRect().width,
    tracks: getComputedStyle(grid).gridTemplateColumns,
    children: Array.from(grid.children, child => child.getBoundingClientRect().width),
  };
});
const result = document.getElementById('result');
result.textContent = JSON.stringify({ ua: navigator.userAgent, devicePixelRatio, cases });
result.dataset.state = 'done';
