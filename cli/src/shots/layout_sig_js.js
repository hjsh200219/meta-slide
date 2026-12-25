() => {
  const W = innerWidth, H = innerHeight, A = W * H, vis = [];
  for (const el of document.querySelectorAll('body *')) {
    if (el.closest('script, style, template, svg, aside.notes, .notes')) continue;
    if (el.checkVisibility && !el.checkVisibility({opacityProperty: true, visibilityProperty: true})) continue;
    const r = el.getBoundingClientRect(); if (r.right <= 1 || r.bottom <= 1 || r.left >= W - 1 || r.top >= H - 1) continue;
    vis.push([el, r]);
  }
  let img = 0, text = 0; const units = new Set();
  for (const [el, r] of vis) {
    const a = Math.min(r.width, W) * Math.min(r.height, H);
    if (el.tagName === 'IMG' && a > 0.2 * A) img = 1;
    for (let n = el.firstChild; n; n = n.nextSibling) if (n.nodeType === 3) text += n.nodeValue.trim().length;
  }
  const key = e => e.tagName.toLowerCase() + (e.classList.length ? '.' + [...e.classList].sort()[0] : '');
  const seen = new Set(vis.map(v => v[0]));
  for (const [el, r] of vis) {
    if (r.width * r.height < 0.004 * A || r.width * r.height > 0.5 * A) continue;
    const p = el.parentElement; if (!p) continue;
    const sib = [...p.children].filter(c => seen.has(c) && key(c) === key(el));
    if (sib.length < 3 || (el.innerText || '').trim().length <= 4) continue;
    // 배치 모양까지 본다 — 한 줄(가로 상자 줄)·한 열·행×열. 같은 상자 부품으로 그린 트리·스윔레인·순환은 서로 다른 틀이다
    const rows = new Set(sib.map(c => Math.round(c.getBoundingClientRect().top / 40))).size;
    const cols = new Set(sib.map(c => Math.round(c.getBoundingClientRect().left / 40))).size;
    units.add(key(p) + '>' + key(el) + '@' + (rows === 1 ? 'row' : cols === 1 ? 'col' : rows + 'x' + cols));
  }
  for (const s of document.querySelectorAll('script[type="text/x-infographic"]')) {
    const box = s.parentElement && s.parentElement.getBoundingClientRect();
    if (s.parentElement.checkVisibility && !s.parentElement.checkVisibility({opacityProperty: true, visibilityProperty: true})) continue;
    if (!box || box.right <= 1 || box.left >= W - 1 || box.bottom <= 1 || box.top >= H - 1) continue;
    const m = s.textContent.match(/infographic\s+([a-z-]+)/); if (m) units.add('ig:' + m[1]);
  }
  // 표가 주인공인 장(보이는 TABLE 이 화면 25% 이상인데 인포그래픽·도식이 없음) · 부록 장(data-ms-appendix) — 12-08 사용자 「테이블로만 되어 있어서 이해하기 힘들어」
  const hasIg = vis.some(([el]) => el.classList && el.classList.contains('ms-ig'));
  const table = vis.some(([el, r]) => el.tagName === 'TABLE' && r.width * r.height > 0.25 * A) && !hasIg ? 1 : 0;
  const appendix = vis.some(([el]) => el.closest('[data-ms-appendix]')) ? 1 : 0;
  return {sig: [...units].sort().join(' | '), img, text, table, appendix};
}