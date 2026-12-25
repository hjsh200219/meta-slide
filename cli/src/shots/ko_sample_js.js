() => {
  const SAMPLE = '발표자료핵심메시지한장한생각강약조절도식요약간지구도헤드라인근거숫자비교정리마무리';
  let k = 0;
  const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  const nodes = []; while (walk.nextNode()) nodes.push(walk.currentNode);
  for (const n of nodes) {
    const p = n.parentElement; if (!p || p.closest('script,style,template,svg,.ms-ig,code,pre')) continue;
    const t = n.nodeValue; if (!/[A-Za-z]{2,}|[぀-ヿ一-鿿]/.test(t)) continue;  // 한 글자 한자·가나도 바꾼다
    n.nodeValue = t.replace(/[A-Za-z]{2,}|[぀-ヿ一-鿿]+/g, w => {
      const len = /[぀-ヿ一-鿿]/.test(w) ? w.length : Math.max(1, Math.round(w.length * 0.6));
      let out = ''; for (let i = 0; i < len; i++) { out += SAMPLE[(k++) % SAMPLE.length]; if (i % 4 === 3 && i < len - 1) out += ' '; }
      return out;  // 실제 한국어처럼 3~4글자마다 띄어 쓴다(띄어쓰기 없는 원문을 그대로 옮기면 keep-all 로 줄이 안 바뀐다)
    });
    // 원문에 남은 전각 문장부호(：，。；！？「」)는 일반 부호로 — 한국어 덱에는 없다
    n.nodeValue = n.nodeValue.replace(/[：]/g, ':').replace(/[，、]/g, ',').replace(/[。]/g, '.')
      .replace(/[；]/g, ';').replace(/[！]/g, '!').replace(/[？]/g, '?').replace(/[「」『』]/g, '"');
  }
  if (window.metaSlideFix) window.metaSlideFix(document);
  return nodes.length;
}