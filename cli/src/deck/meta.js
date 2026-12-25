/* meta-slide — 한글이 든 글자 요소의 좁은 줄간격을 고친다(영문용 값이 한글에서 «없어 보이는» 문제). 자간은 meta-slide.css 가 95% 로 고정한다. */
(function () {
  var HANGUL = /[가-힣]/;
  function ownText(el) { var s = ''; for (var n = el.firstChild; n; n = n.nextSibling) if (n.nodeType === 3) s += n.nodeValue; return s; }
  function fix(root) {
    var els = (root || document).querySelectorAll('body *');
    for (var i = 0; i < els.length; i++) {
      var el = els[i];
      if (!HANGUL.test(ownText(el))) continue;
      var cs = getComputedStyle(el), fs = parseFloat(cs.fontSize) || 16;
      var lh = cs.lineHeight === 'normal' ? fs * 1.2 : parseFloat(cs.lineHeight);
      if (lh < fs * 1.12 && el.getBoundingClientRect().height > lh * 1.5) { el.style.lineHeight = '1.18'; el.setAttribute('data-ms-fix', 'leading'); }
      // 고정폭 서체가 먼저인 한글 글(꼬리말·라벨): 띄어쓰기가 고정폭(0.6em)이라 낱말 사이가 벌어진다 — 한글 본문 서체를 앞에 세운다
      var first = (cs.fontFamily.split(',')[0] || '').replace(/["']/g, '');
      if (/mono|code|courier|consol/i.test(first) && /[가-힣]\s+[가-힣]/.test(ownText(el))) {
        el.style.fontFamily = 'var(--ms-body), ' + cs.fontFamily; el.setAttribute('data-ms-fix', 'mono-kr');
      }
    }
  }
  // 큰 제목 한글이 장 밖으로 넘치면 글자 크기를 줄인다(영문 압축 서체 기준으로 잡은 크기가 한글에서는 넓다). 보이는 장만 잴 수 있어 장을 넘길 때마다 다시 돈다.
  function slideRect(el) {
    var s = el.closest('deck-stage > *, .deck > section, .slide, section');
    var r = s ? s.getBoundingClientRect() : null;
    return r && r.width > 1 ? r : {left: 0, top: 0, right: innerWidth, bottom: innerHeight};
  }
  function over(el, b) { var r = el.getBoundingClientRect(); return r.left < b.left - 2 || r.right > b.right + 2 || r.top < b.top - 2 || r.bottom > b.bottom + 2; }
  function fit(root) {
    var els = (root || document).querySelectorAll('body *');
    for (var i = 0; i < els.length; i++) {
      var el = els[i];
      if (el.hasAttribute('data-ms-fit') || !HANGUL.test(ownText(el))) continue;
      var r = el.getBoundingClientRect(); if (r.width < 1 || r.height < 1) continue;
      var fs0 = parseFloat(getComputedStyle(el).fontSize) || 16; if (fs0 < 40) continue;
      var b = slideRect(el); if (!over(el, b)) continue;
      var fs = fs0;
      while (fs > fs0 * 0.55 && over(el, b)) { fs *= 0.92; el.style.fontSize = fs.toFixed(1) + 'px'; }
      el.setAttribute('data-ms-fit', String(Math.round(fs / fs0 * 100)));
    }
    // 큰 제목이 줄 수가 늘어 아래 글(꼬리말·목록)을 장 밖으로 밀면 그 장의 큰 한글 제목을 함께 줄인다(최소 70%).
    var slides = document.querySelectorAll('deck-stage > *, .deck > section, .slide');
    for (var j = 0; j < slides.length; j++) {
      var sl = slides[j], b = sl.getBoundingClientRect();
      if (b.width < 1 || b.right <= 1 || b.left >= innerWidth - 1) continue;
      var big = [], all = sl.querySelectorAll('*');
      for (var k = 0; k < all.length; k++) {
        var e = all[k], t = ownText(e).trim(); if (!t || !HANGUL.test(t)) continue;
        var f = parseFloat(getComputedStyle(e).fontSize) || 16;
        if (f >= 40) big.push([e, e.dataset.msFs0 ? parseFloat(e.dataset.msFs0) : f]);
      }
      if (!big.length) continue;
      for (var step = 0; step < 5 && pushedOut(sl, b); step++)
        for (var m = 0; m < big.length; m++) {
          var e2 = big[m][0], f0 = big[m][1], cur = parseFloat(getComputedStyle(e2).fontSize);
          if (cur <= f0 * 0.7) continue;
          e2.dataset.msFs0 = f0; e2.style.fontSize = (cur * 0.92).toFixed(1) + 'px'; e2.setAttribute('data-ms-fit', 'pushed');
        }
    }
  }
  function pushedOut(sl, b) {
    var all = sl.querySelectorAll('*');
    for (var k = 0; k < all.length; k++) {
      var e = all[k], t = ownText(e).replace(/[\s.,:;!?'"()\[\]\/%+\-–—·•&@#*]/g, '');
      if (t.length <= 2) continue;
      var r = e.getBoundingClientRect(); if (r.width < 1 || r.height < 1) continue;
      if (r.bottom > b.bottom + 2 && r.top < b.bottom - 1) return true;
    }
    return false;
  }
  window.metaSlideFix = fix;
  window.metaSlideFit = fit;
  function later() { setTimeout(function () { fit(document); }, 450); }
  function run() { fix(document); fit(document); if (document.fonts && document.fonts.ready) document.fonts.ready.then(function () { fix(document); fit(document); }); }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', run); else run();
  addEventListener('keydown', later); addEventListener('click', later); addEventListener('hashchange', later); addEventListener('resize', later);
})();
