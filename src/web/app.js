(function () {
  'use strict';

  const $ = (id) => document.getElementById(id);
  const content = $('content');
  const scroller = $('scroller');
  const store = {
    get(k, d) { try { const v = localStorage.getItem('mdv.' + k); return v === null ? d : v; } catch (_) { return d; } },
    set(k, v) { try { localStorage.setItem('mdv.' + k, v); } catch (_) {} },
  };
  const ipc = (msg) => window.ipc.postMessage(JSON.stringify(msg));

  let currentPath = null;
  let mermaidSeq = 0;

  // ---------------- theme ----------------
  const darkMQ = window.matchMedia('(prefers-color-scheme: dark)');
  let themeMode = store.get('theme', 'auto'); // auto | light | dark
  const isDark = () => themeMode === 'dark' || (themeMode === 'auto' && darkMQ.matches);

  function applyTheme(rerender) {
    const dark = isDark();
    document.documentElement.dataset.theme = dark ? 'dark' : 'light';
    $('gh-light').disabled = dark; $('gh-dark').disabled = !dark;
    $('hl-light').disabled = dark; $('hl-dark').disabled = !dark;
    $('btn-theme').title = 'Theme: ' + themeMode + ' (click to change)';
    $('btn-theme').textContent = themeMode === 'auto' ? '◐' : dark ? '☾' : '☀';
    if (window.mermaid) {
      mermaid.initialize({
        startOnLoad: false,
        securityLevel: 'loose',
        theme: dark ? 'dark' : 'default',
        fontFamily: '-apple-system, "Segoe UI", "Noto Sans", Helvetica, Arial, sans-serif',
      });
    }
    if (rerender) renderMermaid(content);
  }
  $('btn-theme').onclick = () => {
    themeMode = { auto: 'light', light: 'dark', dark: 'auto' }[themeMode];
    store.set('theme', themeMode);
    applyTheme(true);
  };
  darkMQ.addEventListener && darkMQ.addEventListener('change', () => { if (themeMode === 'auto') applyTheme(true); });

  // ---------------- zoom ----------------
  let zoom = parseFloat(store.get('zoom', '1')) || 1;
  function applyZoom() {
    zoom = Math.min(3, Math.max(0.5, Math.round(zoom * 10) / 10));
    content.style.zoom = zoom;
    $('zoom-level').textContent = Math.round(zoom * 100) + '%';
    store.set('zoom', String(zoom));
  }
  $('btn-zoom-in').onclick = () => { zoom += 0.1; applyZoom(); };
  $('btn-zoom-out').onclick = () => { zoom -= 0.1; applyZoom(); };
  $('zoom-level').ondblclick = () => { zoom = 1; applyZoom(); };

  // ---------------- toolbar ----------------
  $('btn-open').onclick = () => ipc({ cmd: 'open_dialog' });
  $('btn-reload').onclick = () => ipc({ cmd: 'reload' });
  $('btn-back').onclick = () => ipc({ cmd: 'back' });
  $('btn-fwd').onclick = () => ipc({ cmd: 'forward' });
  $('btn-toc').onclick = () => toggleToc();
  $('btn-find').onclick = () => openFind();
  $('btn-width').onclick = () => toggleWidth();

  // ---------------- page width: 960 -> 1200 -> full ----------------
  const WIDTHS = [
    { id: 'normal', label: '960' },
    { id: 'wide', label: '1200' },
    { id: 'full', label: 'Full' },
  ];
  let widthIdx = Math.max(0, WIDTHS.findIndex((w) => w.id === store.get('width', store.get('fullWidth', '0') === '1' ? 'full' : 'normal')));
  function applyWidth() {
    const w = WIDTHS[widthIdx];
    WIDTHS.forEach((x) => document.body.classList.toggle('width-' + x.id, x === w));
    const btn = $('btn-width');
    btn.textContent = '↔ ' + w.label;
    btn.classList.toggle('active', widthIdx > 0);
    btn.title = 'Page width: ' + (w.id === 'full' ? 'full window' : w.label + ' px') +
      ' — click to cycle 960 → 1200 → full (Ctrl+Shift+W)';
  }
  function toggleWidth() { widthIdx = (widthIdx + 1) % WIDTHS.length; store.set('width', WIDTHS[widthIdx].id); applyWidth(); }

  // ---------------- loading ----------------
  async function load(keepScroll) {
    let doc;
    try {
      const r = await fetch('/__doc', { cache: 'no-store' });
      doc = await r.json();
    } catch (e) {
      content.innerHTML = '<div class="load-error">Failed to load document: ' + escapeHtml(String(e)) + '</div>';
      return;
    }
    closeFind();
    $('btn-back').disabled = !doc.canBack;
    $('btn-fwd').disabled = !doc.canForward;

    if (doc.empty) {
      currentPath = null;
      $('doc-path').textContent = '';
      document.title = 'Markdown Viewer';
      content.innerHTML = welcomeHtml();
      const b = content.querySelector('#welcome-open');
      if (b) b.onclick = () => ipc({ cmd: 'open_dialog' });
      buildToc();
      return;
    }

    const sameDoc = doc.path === currentPath;
    const savedScroll = keepScroll && sameDoc ? scroller.scrollTop : 0;
    currentPath = doc.path;
    $('doc-path').textContent = doc.path;
    $('doc-path').title = doc.path;
    document.title = doc.name;

    if (doc.error) {
      content.innerHTML = '<div class="load-error">' + escapeHtml(doc.error) + '</div>';
      buildToc();
      return;
    }

    // keep height while re-rendering so the scroll position does not jump
    if (keepScroll && sameDoc) content.style.minHeight = content.offsetHeight + 'px';
    content.innerHTML = doc.html;
    enhance(content);
    buildToc();
    scroller.scrollTop = savedScroll;
    await renderMermaid(content);
    content.style.minHeight = '';
    if (doc.anchor) scrollToAnchor(doc.anchor);
    else scroller.scrollTop = savedScroll;
  }

  function welcomeHtml() {
    return '<div class="welcome"><h1>Markdown Viewer</h1>' +
      '<p><button id="welcome-open" class="btn">Open a Markdown file…</button></p>' +
      '<div class="drop-hint">or drag &amp; drop a <code>.md</code> file here</div>' +
      '<p style="margin-top:32px;font-size:13px">' +
      '<kbd>Ctrl</kbd>+<kbd>O</kbd> open · <kbd>F5</kbd> reload · <kbd>Ctrl</kbd>+<kbd>F</kbd> find · ' +
      '<kbd>Ctrl</kbd>+<kbd>T</kbd> contents · <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>W</kbd> page width · <kbd>Ctrl</kbd>+<kbd>+</kbd>/<kbd>-</kbd> zoom · ' +
      '<kbd>Alt</kbd>+<kbd>&larr;</kbd> back</p></div>';
  }

  function escapeHtml(s) {
    return s.replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  }

  // ---------------- post-processing ----------------
  const ALERTS = {
    note: ['Note', 'M0 8a8 8 0 1 1 16 0A8 8 0 0 1 0 8Zm8-6.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13ZM6.5 7.75A.75.75 0 0 1 7.25 7h1a.75.75 0 0 1 .75.75v2.75h.25a.75.75 0 0 1 0 1.5h-2a.75.75 0 0 1 0-1.5h.25v-2h-.25a.75.75 0 0 1-.75-.75ZM8 6a1 1 0 1 1 0-2 1 1 0 0 1 0 2Z'],
    tip: ['Tip', 'M8 1.5c-2.363 0-4 1.69-4 3.75 0 .984.424 1.625.984 2.304l.214.253c.223.264.47.556.673.848.284.411.537.896.621 1.49a.75.75 0 0 1-1.484.211c-.04-.282-.163-.547-.37-.847a8.456 8.456 0 0 0-.542-.68c-.084-.1-.173-.205-.268-.32C3.201 7.75 2.5 6.766 2.5 5.25 2.5 2.31 4.863 0 8 0s5.5 2.31 5.5 5.25c0 1.516-.701 2.5-1.328 3.259-.095.115-.184.22-.268.319-.207.245-.383.453-.541.681-.208.3-.33.565-.37.847a.751.751 0 0 1-1.485-.212c.084-.593.337-1.078.621-1.489.203-.292.45-.584.673-.848.075-.088.147-.173.213-.253.561-.679.985-1.32.985-2.304 0-2.06-1.637-3.75-4-3.75ZM5.75 12h4.5a.75.75 0 0 1 0 1.5h-4.5a.75.75 0 0 1 0-1.5ZM6 15.25a.75.75 0 0 1 .75-.75h2.5a.75.75 0 0 1 0 1.5h-2.5a.75.75 0 0 1-.75-.75Z'],
    important: ['Important', 'M0 1.75C0 .784.784 0 1.75 0h12.5C15.216 0 16 .784 16 1.75v9.5A1.75 1.75 0 0 1 14.25 13H8.06l-2.573 2.573A1.458 1.458 0 0 1 3 14.543V13H1.75A1.75 1.75 0 0 1 0 11.25Zm1.75-.25a.25.25 0 0 0-.25.25v9.5c0 .138.112.25.25.25h2a.75.75 0 0 1 .75.75v2.19l2.72-2.72a.749.749 0 0 1 .53-.22h6.5a.25.25 0 0 0 .25-.25v-9.5a.25.25 0 0 0-.25-.25Zm7 2.25v2.5a.75.75 0 0 1-1.5 0v-2.5a.75.75 0 0 1 1.5 0ZM9 9a1 1 0 1 1-2 0 1 1 0 0 1 2 0Z'],
    warning: ['Warning', 'M6.457 1.047c.659-1.234 2.427-1.234 3.086 0l6.082 11.378A1.75 1.75 0 0 1 14.082 15H1.918a1.75 1.75 0 0 1-1.543-2.575Zm1.763.707a.25.25 0 0 0-.44 0L1.698 13.132a.25.25 0 0 0 .22.368h12.164a.25.25 0 0 0 .22-.368Zm.53 3.996v2.5a.75.75 0 0 1-1.5 0v-2.5a.75.75 0 0 1 1.5 0ZM9 11a1 1 0 1 1-2 0 1 1 0 0 1 2 0Z'],
    caution: ['Caution', 'M4.47.22A.749.749 0 0 1 5 0h6c.199 0 .389.079.53.22l4.25 4.25c.141.14.22.331.22.53v6a.749.749 0 0 1-.22.53l-4.25 4.25A.749.749 0 0 1 11 16H5a.749.749 0 0 1-.53-.22L.22 11.53A.749.749 0 0 1 0 11V5c0-.199.079-.389.22-.53Zm.84 1.28L1.5 5.31v5.38l3.81 3.81h5.38l3.81-3.81V5.31L10.69 1.5ZM8 4a.75.75 0 0 1 .75.75v3.5a.75.75 0 0 1-1.5 0v-3.5A.75.75 0 0 1 8 4Zm0 8a1 1 0 1 1 0-2 1 1 0 0 1 0 2Z'],
  };

  function enhance(root) {
    // GFM alerts
    root.querySelectorAll('blockquote[class^="markdown-alert-"]').forEach((bq) => {
      const kind = bq.className.replace('markdown-alert-', '');
      const a = ALERTS[kind];
      if (!a) return;
      bq.classList.add('markdown-alert');
      const t = document.createElement('p');
      t.className = 'markdown-alert-title';
      t.innerHTML = '<svg class="octicon" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="' + a[1] + '"></path></svg>' + a[0];
      bq.insertBefore(t, bq.firstChild);
    });

    // code blocks: mermaid -> placeholder, others -> highlight + copy button
    root.querySelectorAll('pre > code').forEach((code) => {
      const pre = code.parentElement;
      const lang = (code.className.match(/language-([\w+#.-]+)/) || [])[1];
      if (lang && lang.toLowerCase() === 'mermaid') {
        const box = document.createElement('div');
        box.className = 'mermaid-box';
        box.dataset.src = code.textContent;
        pre.replaceWith(box);
        return;
      }
      if (window.hljs) {
        try {
          if (lang && hljs.getLanguage(lang)) hljs.highlightElement(code);
          else if (!lang && code.textContent.length < 20000) {
            const r = hljs.highlightAuto(code.textContent);
            if (r.relevance > 5) { code.innerHTML = r.value; code.classList.add('hljs'); }
          }
        } catch (_) {}
      }
      const btn = document.createElement('button');
      btn.className = 'copy-btn';
      btn.textContent = 'Copy';
      btn.onclick = (e) => { e.stopPropagation(); copyText(code.textContent).then(() => { btn.textContent = 'Copied'; setTimeout(() => (btn.textContent = 'Copy'), 1200); }); };
      pre.appendChild(btn);
    });

    // tables: wrap for horizontal scroll is handled by github css (display:block; overflow:auto)

    // images
    root.querySelectorAll('img').forEach((img) => {
      img.addEventListener('error', () => { img.classList.add('broken'); img.title = 'Image not found: ' + img.getAttribute('src'); }, { once: true });
      if (!img.closest('a')) {
        img.classList.add('zoomable');
        img.addEventListener('click', () => openImageOverlay(img));
      }
    });

    // task list checkboxes are rendered disabled by pulldown-cmark already
  }

  function copyText(text) {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      return navigator.clipboard.writeText(text).catch(() => legacyCopy(text));
    }
    return Promise.resolve(legacyCopy(text));
  }
  function legacyCopy(text) {
    const ta = document.createElement('textarea');
    ta.value = text; ta.style.position = 'fixed'; ta.style.opacity = '0';
    document.body.appendChild(ta); ta.select();
    try { document.execCommand('copy'); } catch (_) {}
    ta.remove();
  }

  // ---------------- mermaid ----------------
  async function renderMermaid(root) {
    if (!window.mermaid) return;
    const boxes = root.querySelectorAll('.mermaid-box');
    for (const box of boxes) {
      const src = box.dataset.src;
      const id = 'mmd-' + (++mermaidSeq);
      try {
        const { svg, bindFunctions } = await mermaid.render(id, src);
        box.classList.remove('mermaid-error');
        box.innerHTML = svg + '<span class="hint">click to zoom</span>';
        if (bindFunctions) bindFunctions(box);
        box.onclick = (e) => {
          if (e.target.closest('a')) return; // links inside diagrams
          const el = box.querySelector('svg');
          if (el) openSvgOverlay(el);
        };
      } catch (err) {
        const stray = document.getElementById('d' + id);
        if (stray) stray.remove();
        box.classList.add('mermaid-error');
        box.onclick = null;
        box.textContent = 'Mermaid error: ' + ((err && err.message) || err) + '\n\n' + src;
      }
    }
  }

  // ---------------- zoom / pan overlay ----------------
  let panZoom = null;
  const overlay = $('overlay');
  const stage = $('overlay-stage');

  function showOverlay(svg) {
    stage.innerHTML = '';
    stage.appendChild(svg);
    overlay.hidden = false;
    requestAnimationFrame(() => {
      panZoom = svgPanZoom(svg, {
        zoomEnabled: true, panEnabled: true, controlIconsEnabled: false,
        dblClickZoomEnabled: true, mouseWheelZoomEnabled: true, preventMouseEventsDefault: true,
        zoomScaleSensitivity: 0.25, minZoom: 0.05, maxZoom: 200, fit: true, center: true,
      });
    });
  }

  function openSvgOverlay(src) {
    const svg = src.cloneNode(true);
    svg.removeAttribute('style');
    svg.removeAttribute('width');
    svg.removeAttribute('height');
    if (!svg.getAttribute('viewBox')) {
      const bb = src.getBBox();
      svg.setAttribute('viewBox', [bb.x, bb.y, bb.width, bb.height].join(' '));
    }
    showOverlay(svg);
  }

  function openImageOverlay(img) {
    const w = img.naturalWidth || img.width, h = img.naturalHeight || img.height;
    if (!w || !h) return;
    const NS = 'http://www.w3.org/2000/svg';
    const svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('viewBox', '0 0 ' + w + ' ' + h);
    const im = document.createElementNS(NS, 'image');
    im.setAttribute('href', img.currentSrc || img.src);
    im.setAttribute('width', w); im.setAttribute('height', h);
    svg.appendChild(im);
    showOverlay(svg);
  }

  function closeOverlay() {
    if (panZoom) { try { panZoom.destroy(); } catch (_) {} panZoom = null; }
    overlay.hidden = true;
    stage.innerHTML = '';
  }
  $('ov-close').onclick = closeOverlay;
  $('ov-zoom-in').onclick = () => panZoom && panZoom.zoomIn();
  $('ov-zoom-out').onclick = () => panZoom && panZoom.zoomOut();
  $('ov-reset').onclick = () => { if (panZoom) { panZoom.resize(); panZoom.fit(); panZoom.center(); } };
  window.addEventListener('resize', () => { if (panZoom) { panZoom.resize(); panZoom.fit(); panZoom.center(); } });

  // ---------------- links ----------------
  function scrollToAnchor(raw) {
    let id = raw;
    try { id = decodeURIComponent(raw); } catch (_) {}
    const el = document.getElementById(id) || document.getElementsByName(id)[0] ||
      document.getElementById(id.toLowerCase());
    if (el) el.scrollIntoView({ block: 'start' });
  }

  document.addEventListener('click', (e) => {
    const a = e.target.closest('a[href]');
    if (!a) return;
    if (a.closest('#overlay')) { e.preventDefault(); return; }
    const href = a.getAttribute('href');
    e.preventDefault();
    if (!href) return;
    if (href.startsWith('#')) { scrollToAnchor(href.slice(1)); return; }
    ipc({ cmd: 'link', href });
  });

  // ---------------- table of contents ----------------
  let tocVisible = store.get('toc', '0') === '1';
  function buildToc() {
    const toc = $('toc');
    toc.innerHTML = '';
    const hs = content.querySelectorAll('h1[id], h2[id], h3[id], h4[id], h5[id], h6[id]');
    if (!hs.length) { toc.innerHTML = '<div class="empty">No headings</div>'; }
    hs.forEach((h) => {
      const lvl = +h.tagName[1];
      const a = document.createElement('a');
      a.href = '#' + h.id;
      a.textContent = h.textContent;
      a.title = h.textContent;
      a.style.paddingLeft = (6 + (lvl - 1) * 12) + 'px';
      if (lvl === 1) a.style.fontWeight = '600';
      toc.appendChild(a);
    });
    toc.hidden = !tocVisible;
    $('btn-toc').classList.toggle('active', tocVisible);
  }
  function toggleToc() { tocVisible = !tocVisible; store.set('toc', tocVisible ? '1' : '0'); buildToc(); }

  // ---------------- find ----------------
  let marks = [], markIdx = -1;
  function clearMarks() {
    marks.forEach((m) => { const p = m.parentNode; if (p) { p.replaceChild(document.createTextNode(m.textContent), m); p.normalize(); } });
    marks = []; markIdx = -1;
  }
  function doFind(q) {
    clearMarks();
    $('find-status').textContent = '';
    if (!q) return;
    const needle = q.toLowerCase();
    const walker = document.createTreeWalker(content, NodeFilter.SHOW_TEXT, {
      acceptNode: (n) => n.parentElement.closest('svg, script, style, .copy-btn') ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT,
    });
    const nodes = [];
    while (walker.nextNode()) nodes.push(walker.currentNode);
    for (const node of nodes) {
      const text = node.nodeValue, lower = text.toLowerCase();
      let idx = lower.indexOf(needle);
      if (idx < 0) continue;
      const frag = document.createDocumentFragment();
      let last = 0;
      while (idx >= 0 && marks.length < 5000) {
        frag.appendChild(document.createTextNode(text.slice(last, idx)));
        const m = document.createElement('mark');
        m.className = 'mdv-find';
        m.textContent = text.slice(idx, idx + needle.length);
        frag.appendChild(m); marks.push(m);
        last = idx + needle.length;
        idx = lower.indexOf(needle, last);
      }
      frag.appendChild(document.createTextNode(text.slice(last)));
      node.parentNode.replaceChild(frag, node);
    }
    step(1);
  }
  function step(dir) {
    if (!marks.length) { $('find-status').textContent = $('find-input').value ? 'No results' : ''; return; }
    if (markIdx >= 0) marks[markIdx].classList.remove('current');
    markIdx = (markIdx + dir + marks.length) % marks.length;
    const m = marks[markIdx];
    m.classList.add('current');
    m.scrollIntoView({ block: 'center' });
    $('find-status').textContent = (markIdx + 1) + ' / ' + marks.length;
  }
  function openFind() {
    $('findbar').hidden = false;
    const inp = $('find-input');
    const sel = String(window.getSelection() || '').trim();
    if (sel && sel.length < 200 && !sel.includes('\n')) inp.value = sel;
    inp.focus(); inp.select();
    if (inp.value) doFind(inp.value);
  }
  function closeFind() { clearMarks(); $('findbar').hidden = true; }
  let findTimer = null;
  $('find-input').addEventListener('input', (e) => { clearTimeout(findTimer); findTimer = setTimeout(() => doFind(e.target.value), 150); });
  $('find-input').addEventListener('keydown', (e) => {
    if (e.key === 'Enter') { e.preventDefault(); if (!marks.length) doFind(e.target.value); else step(e.shiftKey ? -1 : 1); }
    else if (e.key === 'Escape') { e.preventDefault(); closeFind(); }
  });
  $('find-next').onclick = () => step(1);
  $('find-prev').onclick = () => step(-1);
  $('find-close').onclick = closeFind;

  // ---------------- keyboard ----------------
  document.addEventListener('keydown', (e) => {
    const ctrl = e.ctrlKey || e.metaKey;
    if (!overlay.hidden) {
      if (e.key === 'Escape') { closeOverlay(); e.preventDefault(); }
      else if (panZoom && (e.key === '+' || e.key === '=')) panZoom.zoomIn();
      else if (panZoom && e.key === '-') panZoom.zoomOut();
      else if (e.key === '0') $('ov-reset').click();
      return;
    }
    if (ctrl && e.key.toLowerCase() === 'o') { e.preventDefault(); ipc({ cmd: 'open_dialog' }); }
    else if (e.key === 'F5' || (ctrl && e.key.toLowerCase() === 'r')) { e.preventDefault(); ipc({ cmd: 'reload' }); }
    else if (ctrl && e.key.toLowerCase() === 'f') { e.preventDefault(); openFind(); }
    else if (e.key === 'F3') { e.preventDefault(); step(e.shiftKey ? -1 : 1); }
    else if (ctrl && e.shiftKey && e.key.toLowerCase() === 'w') { e.preventDefault(); toggleWidth(); }
    else if (ctrl && e.key.toLowerCase() === 't') { e.preventDefault(); toggleToc(); }
    else if (ctrl && (e.key === '=' || e.key === '+')) { e.preventDefault(); zoom += 0.1; applyZoom(); }
    else if (ctrl && e.key === '-') { e.preventDefault(); zoom -= 0.1; applyZoom(); }
    else if (ctrl && e.key === '0') { e.preventDefault(); zoom = 1; applyZoom(); }
    else if (e.altKey && e.key === 'ArrowLeft') { e.preventDefault(); ipc({ cmd: 'back' }); }
    else if (e.altKey && e.key === 'ArrowRight') { e.preventDefault(); ipc({ cmd: 'forward' }); }
    else if (e.key === 'Escape' && !$('findbar').hidden) { closeFind(); }
    else if (e.key === 'Home' && !isEditable(e.target)) { scroller.scrollTop = 0; }
    else if (e.key === 'End' && !isEditable(e.target)) { scroller.scrollTop = scroller.scrollHeight; }
  });
  function isEditable(t) { return t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable); }

  // Ctrl + mouse wheel zoom for the document
  scroller.addEventListener('wheel', (e) => {
    if (!e.ctrlKey) return;
    e.preventDefault();
    zoom += e.deltaY < 0 ? 0.1 : -0.1;
    applyZoom();
  }, { passive: false });

  // prevent the webview from navigating to dropped files (Rust handles the drop)
  window.addEventListener('dragover', (e) => e.preventDefault());
  window.addEventListener('drop', (e) => e.preventDefault());

  // ---------------- init ----------------
  let reloadTimer = null;
  window.mdv = {
    load(keepScroll) {
      // debounce bursts of file-change notifications
      clearTimeout(reloadTimer);
      reloadTimer = setTimeout(() => load(keepScroll), keepScroll ? 120 : 0);
    },
  };
  applyTheme(false);
  applyZoom();
  applyWidth();
  load(false);
})();
