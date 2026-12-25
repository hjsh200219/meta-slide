() => [...document.querySelectorAll('.ms-ig[data-ms-diagram]')].filter((e => !e.checkVisibility || e.checkVisibility({opacityProperty: true, visibilityProperty: true}))).map(ig => {
  const svg = ig.querySelector('svg'); if (!svg) return null;
  const b = svg.getBoundingClientRect(); if (b.width < 1 || b.right <= 1 || b.bottom <= 1 || b.left >= innerWidth - 1 || b.top >= innerHeight - 1) return null;
  return {name: ig.dataset.msDiagram, svg: svg.outerHTML};
}).filter(Boolean)