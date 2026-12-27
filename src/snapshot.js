// Собирает видимые элементы управления. Решения принимает Rust по общему словарю.
((captchaSelector) => {
  const items = [], els = [];
  let captcha = false;
  const clean = (s) => (s || '').replace(/\s+/g, ' ').trim();
  const visible = (e) => {
    const r = e.getBoundingClientRect();
    if (r.width < 1 || r.height < 1) return false;
    const s = e.ownerDocument.defaultView.getComputedStyle(e);
    return s.visibility !== 'hidden' && s.display !== 'none' && s.opacity !== '0';
  };
  const label = (e) => {
    const img = e.querySelector('img[alt]');
    return [e.innerText, e.tagName === 'INPUT' ? e.value : '', e.getAttribute('aria-label'),
      e.title, e.alt, img && img.alt].map(clean).find(Boolean) || '';
  };
  const context = (e) => {
    const l = e.labels && [...e.labels].map((x) => clean(x.innerText)).join(' ');
    if (clean(l)) return clean(l);
    if (e.getAttribute('aria-label')) return clean(e.getAttribute('aria-label'));
    let p = e.parentElement;
    for (let i = 0; p && i < 3; i++, p = p.parentElement) {
      if (p.querySelectorAll('input[type=checkbox],[role=checkbox]').length > 1) break;
      const t = clean(p.innerText);
      if (t) return t.length <= 400 ? t : '';
    }
    return '';
  };
  const add = (e, kind, text) => {
    const form = e.form || e.closest('form');
    items.push({
      kind, text: text.slice(0, 500),
      hint: [e.id, e.getAttribute('name'), e.getAttribute('class')].filter(Boolean).join(' '),
      required: !!e.required || e.getAttribute('aria-required') === 'true',
      checked: !!e.checked || e.getAttribute('aria-checked') === 'true',
      disabled: !!e.disabled || e.getAttribute('aria-disabled') === 'true',
      in_form: !!form,
      submit: !!form && (e.type === 'submit' || e.type === 'image'),
    });
    els.push(e);
  };
  const scan = (root) => {
    if ([...root.querySelectorAll(captchaSelector)].length) captcha = true;
    for (const e of root.querySelectorAll('*')) {
      if (e.shadowRoot) scan(e.shadowRoot);
      const tag = e.tagName, type = (e.type || '').toLowerCase(), role = e.getAttribute('role');
      if (tag === 'IFRAME') {
        try { if (visible(e) && e.contentDocument) scan(e.contentDocument); } catch (_) {}
      } else if ((tag === 'INPUT' && type === 'checkbox') || role === 'checkbox') {
        // Сам input часто скрыт под нарисованной галочкой, достаточно видимой подписи.
        const l = e.labels && e.labels[0];
        if (visible(e) || (l && visible(l)) || (e.parentElement && visible(e.parentElement)))
          add(e, 'checkbox', context(e));
      } else if (!visible(e)) {
        continue;
      } else if (tag === 'BUTTON' || role === 'button' ||
                 (tag === 'INPUT' && ['submit', 'button', 'image'].includes(type))) {
        if (type !== 'reset') add(e, 'button', label(e));
      } else if (tag === 'A') {
        add(e, 'link', label(e));
      } else if (tag === 'INPUT' && type === 'password') {
        add(e, 'password', '');
      } else if (tag === 'INPUT' && ['text', 'email', 'tel', 'number'].includes(type) && !e.value) {
        add(e, ['email', 'tel'].includes(type) ? 'password' : 'text',
          clean([e.placeholder, e.getAttribute('aria-label')].join(' ')));
      }
    }
  };
  scan(document);
  window.__captiveAuto = els;
  return { captcha, items, url: location.href };
})(__CAPTCHA__)
