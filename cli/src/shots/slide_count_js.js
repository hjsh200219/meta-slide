() => {
  const ds = document.querySelector('deck-stage'); if (ds) return ds.children.length;
  const dk = document.querySelectorAll('.deck > section, .deck > .slide'); if (dk.length) return dk.length;
  const s = [...document.querySelectorAll('.slide')].filter(e => !e.parentElement.closest('.slide')); if (s.length) return s.length;
  return document.querySelectorAll('section').length || 1;
}