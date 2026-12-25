() => document.querySelectorAll('deck-stage').forEach(d => d.shadowRoot &&
  d.shadowRoot.querySelectorAll('.overlay').forEach(o => { o.style.display = 'none'; }))