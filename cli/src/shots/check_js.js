() => {
  const HANGUL = /[가-힣]/;
  const own = el => { let s=''; for (let n=el.firstChild;n;n=n.nextSibling) if (n.nodeType===3) s+=n.nodeValue; return s; };
  const W = innerWidth, H = innerHeight, out = [], ko = [];
  let k = 0;
  document.querySelectorAll('[data-ms-k]').forEach(e => e.removeAttribute('data-ms-k'));
  for (const el of document.querySelectorAll('body *')) {
    const t = own(el).trim(); if (!t) continue;
    if (el.closest('aside.notes, .notes, [data-notes], script, style, template')) continue;  // 발표자 노트는 화면 밖에 숨겨 둔 글
    if (el.checkVisibility && !el.checkVisibility({opacityProperty: true, visibilityProperty: true})) continue;
    const r = el.getBoundingClientRect(); if (r.width < 1 || r.height < 1) continue;
    if (r.right <= 1 || r.bottom <= 1 || r.left >= W - 1 || r.top >= H - 1) continue;  // 화면 완전히 밖(노트 서랍 등)은 의도된 것
    const cs = getComputedStyle(el);
    // 「01」「26」「A」「GO!」처럼 일부러 밖으로 걸친 장식 글자(견본 치환 뒤 한두 글자 한글 포함)
    const core = t.replace(/[\s.,:;!?'"()\[\]\/%+\-–—·•&@#*]/g, '');
    const deco = (!HANGUL.test(t) && core.length <= 3) || core.length <= 2;
    if (!deco && (r.left < -2 || r.right > W + 2 || r.bottom > H + 2 || r.top < -2)) out.push({kind: 'out-of-canvas', text: t.slice(0, 40)});
    const clip = /(hidden|clip)/.test(cs.overflow + cs.overflowX + cs.overflowY) || cs.textOverflow === 'ellipsis';
    const fpx = parseFloat(cs.fontSize) || 16;  // 한 줄 글은 한글 글리프가 줄 높이 위아래로 조금 걸쳐도 잘린 것이 아니다
    if (clip && (el.scrollWidth > el.clientWidth + 2 || el.scrollHeight > el.clientHeight + Math.max(2, fpx * 0.35))) out.push({kind: 'clipped', text: t.slice(0, 40)});
    if (HANGUL.test(t) && k < 12) {
      // 기호(◎·⬇·이모지 등 한글·영문·숫자·흔한 부호가 아닌 글자) 수 — 그만큼의 시스템 서체 사용은 한글 대체가 아니다
      const sym = [...t].filter(c => !/[\uac00-\ud7a3A-Za-z0-9\s.,:;!?'"()\[\]\/%+\-–—·•&@#*=<>_~|]/.test(c)).length;
      el.setAttribute('data-ms-k', String(k++)); ko.push({t: t.slice(0, 30), sym});
    }
  }
  // 상자와 글 겹침 — 바탕·테두리가 있는 상자 위에 그 상자에 속하지 않은 글이 걸친 곳(10-23 AX 덱 흐름도 갈림 상자 위 결과 줄)
  const boxes = [];
  for (const el of document.querySelectorAll('body *')) {
    if (el.closest('svg, script, style, template, .ms-ig')) continue;
    if (el.checkVisibility && !el.checkVisibility({opacityProperty: true, visibilityProperty: true})) continue;  // deck-stage 는 모든 장을 겹쳐 두고 숨긴다
    const r = el.getBoundingClientRect(); if (r.width < 60 || r.height < 40 || r.right <= 1 || r.bottom <= 1 || r.left >= W - 1 || r.top >= H - 1) continue;
    if (r.width * r.height > 0.5 * W * H) continue;  // 장 배경 판
    const cs = getComputedStyle(el);
    const bg = cs.backgroundColor.match(/[\d.]+/g), bgOn = bg && (bg.length < 4 || parseFloat(bg[3]) > 0.05);
    const sides = ['Top', 'Right', 'Bottom', 'Left'].filter(s => cs['border' + s + 'Style'] !== 'none' && parseFloat(cs['border' + s + 'Width']) >= 1).length;
    if (cs.position === 'fixed' || !(bgOn || sides >= 3)) continue;
    if (!(el.innerText || '').trim()) continue;  // 글이 든 카드끼리만 — 장식 도형 위에 일부러 얹은 글은 디자인이다
    boxes.push({el, r});
  }
  const texts = [];
  for (const el of document.querySelectorAll('body *')) {
    const t = own(el).trim(); if (!t || el.closest('svg, script, style, template, .ms-ig, aside.notes, .notes')) continue;
    if (el.checkVisibility && !el.checkVisibility({opacityProperty: true, visibilityProperty: true})) continue;
    const r = el.getBoundingClientRect(); if (r.width < 1 || r.height < 1 || r.right <= 1 || r.bottom <= 1 || r.left >= W - 1 || r.top >= H - 1) continue;
    const core = t.replace(/[\s.,:;!?'"()\[\]\/%+\-–—·•&@#*←→]/g, '');
    if ((!HANGUL.test(t) && core.length <= 3) || core.length <= 2 || getComputedStyle(el).position === 'fixed') continue;  // 장 번호·화살표 같은 장식 글
    texts.push({el, r, t});
  }
  // 제목과 본문 사이를 가르는 전폭 가로줄 — 템플릿 장식이라 덱마다 따라온다(2026-12-23 사용자 「목차와 본문 사이 줄은 없애」)
  const size = x => parseFloat(getComputedStyle(x.el).fontSize) || 0;
  const heads = texts.filter(x => x.r.top < H * 0.4 && size(x) >= 36);
  if (heads.length) {
    const top = heads.reduce((a, x) => size(x) > size(a) ? x : a);
    for (const el of document.querySelectorAll('body *')) {
      if (el.closest('svg, table, script, style, template, .ms-ig')) continue;
      if (el.checkVisibility && !el.checkVisibility({opacityProperty: true, visibilityProperty: true})) continue;
      const r = el.getBoundingClientRect(); if (r.width < W * 0.6 || r.right <= 1 || r.left >= W - 1) continue;
      const cs = getComputedStyle(el), on = s => cs['border' + s + 'Style'] !== 'none' && parseFloat(cs['border' + s + 'Width']) >= 0.5;
      if (on('Left') || on('Right')) continue;  // 테두리 두른 판은 줄이 아니다
      const bg = cs.backgroundColor.match(/[\d.]+/g), bar = r.height > 0 && r.height <= 6 && ((bg && (bg.length < 4 || parseFloat(bg[3]) > 0.05)) || cs.backgroundImage !== 'none');
      const ys = [...(on('Bottom') ? [r.bottom] : []), ...(on('Top') ? [r.top] : []), ...(bar ? [r.top] : [])];
      if (ys.some(y => y >= top.r.bottom - 2 && y <= top.r.bottom + H * 0.14)) { out.push({kind: 'title-rule', text: top.t.slice(0, 40)}); break; }
    }
  }
  let bo = 0;
  for (const x of texts) for (const b of boxes) {
    if (b.el.contains(x.el) || x.el.contains(b.el)) continue;
    const w = Math.min(x.r.right, b.r.right) - Math.max(x.r.left, b.r.left), h = Math.min(x.r.bottom, b.r.bottom) - Math.max(x.r.top, b.r.top);
    if (!(w > 2 && h > 2 && w * h > 0.3 * x.r.width * x.r.height)) continue;
    // 판 안에 통째로 들어간 글(장 번호·창 안 글)은 그 판의 글과 부딪칠 때만 — 가장자리에 걸친 글은 그대로 겹침
    if (w * h > 0.95 * x.r.width * x.r.height && !texts.some(y => y !== x && b.el.contains(y.el) && !y.el.contains(x.el) && !x.el.contains(y.el) &&
        Math.min(x.r.right, y.r.right) - Math.max(x.r.left, y.r.left) > 2 && Math.min(x.r.bottom, y.r.bottom) - Math.max(x.r.top, y.r.top) > 2)) continue;
    // 자기 바탕을 깔고 얹은 글(테두리 위 이름표·카드 위 스티커)은 디자인이다
    let lab = false;
    for (let e = x.el; e && !e.contains(b.el); e = e.parentElement) { const c = getComputedStyle(e).backgroundColor.match(/[\d.]+/g); if (c && (c.length < 4 || parseFloat(c[3]) > 0.5)) { lab = true; break; } }
    if (lab) continue;
    if (bo++ < 3) out.push({kind: 'box-overlap', text: x.t.slice(0, 40)}); break;
  }
  // 글끼리 겹침 — 서로 포함하지 않는 두 본문 글의 실제 글자 영역이 작은 쪽의 30% 넘게 겹침(12-08 이헬스 덱: 스타일이 빠진 비교 장 글이 헤드라인 위에 겹쳤는데 통과)
  // 글자 영역은 서체의 위아래 여백(줄 머리·꼬리)까지 잡혀 큰 숫자 바로 아래 설명 줄과 «겹친» 것으로 보인다 — 글자 크기의 20%씩 깎아 글자 몸통만 잰다
  // 비스듬히 돌린 카드·도장 안의 글은 화면 기준 직사각형으로 재면 위아래 줄이 겹쳐 보인다 — 회전된 조상이 있으면 뺀다(12-08 retro-zine 오탐)
  const rotated = el => { for (let e = el; e && e !== document.body; e = e.parentElement) { const m = getComputedStyle(e).transform; if (m && m !== 'none') { const v = m.match(/-?[\d.e]+/g).map(Number); if (Math.abs(v[1]) > 0.01) return true; } } return false; };
  const tr = texts.filter(x => parseFloat(getComputedStyle(x.el).fontSize) < 100 && !rotated(x.el)).map(x => {
    // 줄마다 따로 잰다 — 두 줄로 꺾인 강조 글(span)을 큰 사각형 하나로 재면 옆 글을 덮은 것으로 보인다(12-08 ns-bold-typography 오탐)
    const rg = document.createRange(); rg.selectNodeContents(x.el); const f = (parseFloat(getComputedStyle(x.el).fontSize) || 16) * 0.2;
    const g = [...rg.getClientRects()].filter(r => r.width > 1 && r.height > 1).map(r => ({left: r.left, right: r.right, top: r.top + f, bottom: r.bottom - f}));
    return {...x, g}; });
  const hit = (a, c) => { const w = Math.min(a.right, c.right) - Math.max(a.left, c.left), h = Math.min(a.bottom, c.bottom) - Math.max(a.top, c.top);
    return w > 2 && h > 2 && w * h > 0.3 * Math.min((a.right - a.left) * (a.bottom - a.top), (c.right - c.left) * (c.bottom - c.top)); };
  let to = 0;
  for (let i = 0; i < tr.length && to < 3; i++) for (let j = i + 1; j < tr.length; j++) {
    const a = tr[i], c = tr[j]; if (a.el.contains(c.el) || c.el.contains(a.el)) continue;
    if (a.g.some(ra => c.g.some(rc => hit(ra, rc)))) { out.push({kind: 'text-overlap', text: a.t.slice(0, 20) + ' ↔ ' + c.t.slice(0, 20)}); to++; break; }
  }

  // 인포그래픽 가독성 — 가장 작은 글자(화면 px)·글끼리 겹침·칸을 넘친 글. 세로로 길거나 항목이 많은 모양은 장에서 작게 그려진다(10-22 AX 덱)
  for (const ig of document.querySelectorAll('.ms-ig')) {
    if (ig.checkVisibility && !ig.checkVisibility({opacityProperty: true, visibilityProperty: true})) continue;  // deck-stage 는 모든 장을 겹쳐 두고 숨긴다(10-23 AX 덱 — 숨은 장의 인포그래픽이 모든 장에 잡힘)
    const svg = ig.querySelector('svg'); if (!svg || !svg.viewBox || !svg.viewBox.baseVal.width) continue;
    const box = svg.getBoundingClientRect(); if (box.right <= 1 || box.bottom <= 1 || box.left >= W - 1 || box.top >= H - 1 || box.width < 1) continue;  // 지금 장에 보이는 것만
    const vb = svg.viewBox.baseVal, sc = Math.min(box.width / vb.width, box.height / vb.height);
    const name = ig.dataset.msDiagram || ((ig.querySelector('script') || {}).textContent || '').trim().split('\n')[0].replace('infographic ', '');
    // <title>·<desc>·<defs> 안 글은 그려지지 않는다 — 직접 그린 도식의 접근성 글이 「작은 글자」로 잡히지 않게
    const rs = [...svg.querySelectorAll('*')].filter(e => e.children.length === 0 && e.textContent.trim() && !e.closest('title, desc, defs, metadata')).map(e => {
      const rg = document.createRange(); rg.selectNodeContents(e); const b = rg.getBoundingClientRect(), bb = e.getBoundingClientRect();
      // 칸(foreignObject)에 든 글이 두 줄 이상 꺾인 채 칸 폭을 꽉 채우면 둥근 테두리·칸 끝에 걸린다(12-08 이헬스 덱 AntV 좌우 비교 알약 칸)
      const fo = e.closest('foreignObject'), fb = fo && fo.getBoundingClientRect(), lh = parseFloat(getComputedStyle(e).fontSize) || 16;
      const tight = !!(fb && fb.width > 0 && b.height > lh * 1.6 && b.width >= fb.width - 6);
      return {px: parseFloat(getComputedStyle(e).fontSize) * sc, b, spill: bb.height > 0 && b.height > bb.height + 3, tight}; });
    if (!rs.length) continue;
    const minpx = Math.min(...rs.map(x => x.px));
    if (minpx < 20) out.push({kind: 'ig-small', text: `${name} 가장 작은 글자 ${Math.round(minpx)}px`});
    let over = rs.filter(x => x.spill).length;
    for (let i = 0; i < rs.length; i++) for (let j = i + 1; j < rs.length; j++) {
      const a = rs[i].b, c = rs[j].b, w = Math.min(a.right, c.right) - Math.max(a.left, c.left), h = Math.min(a.bottom, c.bottom) - Math.max(a.top, c.top);
      if (w > 2 && h > 2 && w * h > 0.15 * Math.min(a.width * a.height, c.width * c.height)) over++;
    }
    if (over) out.push({kind: 'ig-overlap', text: `${name} 겹치거나 넘친 글 ${over}곳`});
    const tight = rs.filter(x => x.tight).length;
    if (tight) out.push({kind: 'ig-tight', text: `${name} 칸을 꽉 채워 꺾인 글 ${tight}곳 — 글을 줄이거나 칸이 넓은 모양으로`});
  }
  return {issues: out, ko};
}