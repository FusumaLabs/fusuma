// Auto-placed one-track children. Positions are relative to the grid border box.
const cases = ['empty', 'one', 'two', 'four', 'fill'].map(id => {
  const grid = document.getElementById(id);
  const box = grid.getBoundingClientRect();
  return {
    id,
    width: box.width,
    tracks: getComputedStyle(grid).gridTemplateColumns,
    children: Array.from(grid.children, child => {
      const rect = child.getBoundingClientRect();
      return { x: rect.x - box.x, width: rect.width };
    }),
  };
});
const result = document.getElementById('result');
result.textContent = JSON.stringify({ ua: navigator.userAgent, devicePixelRatio, cases });
result.dataset.state = 'done';
