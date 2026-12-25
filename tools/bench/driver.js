// Bench driver: lets the test scripts press and read the test copy's pages, from a fixed list of operations.
// It runs no code from outside, and every call to the Rust core goes through guard.js.
;(() => {
  const { calls, blocked, beats, kept } = window.__bench
  const errors = [],
    ticks = [],
    vis = []
  const real = window.__TAURI_INTERNALS__.invoke // for the test copy's own window only: size, minimize
  addEventListener('error', (e) => errors.push({ t: Date.now(), m: String(e.message) }))
  addEventListener('unhandledrejection', (e) =>
    errors.push({ t: Date.now(), m: String(e.reason?.message ?? JSON.stringify(e.reason)) }),
  )
  /* eslint-disable no-console -- it listens to both and passes them on */
  for (const k of ['error', 'warn']) {
    const f = console[k]
    console[k] = (...a) => {
      errors.push({ t: Date.now(), m: k + ': ' + a.map(String).join(' ').slice(0, 300) })
      f(...a)
    }
  }
  /* eslint-enable no-console */
  document.addEventListener('visibilitychange', () => vis.push([Date.now(), document.visibilityState]))
  setInterval(() => {
    ticks.push(Date.now())
    if (ticks.length > 40000) ticks.shift()
  }, 100)
  const wait = (ms) => new Promise((r) => setTimeout(r, ms))
  const shown = (e) => e.offsetParent || e.getClientRects().length
  const find = (c) => {
    const all = c.testid
      ? [...document.querySelectorAll(`[data-testid="${CSS.escape(c.testid)}"]`)]
      : c.sel
        ? [...document.querySelectorAll(c.sel)]
        : [
            ...document.querySelectorAll(
              'button,a,[role=radio],[role=option],[role=tab],[role=button],[role=combobox],label',
            ),
          ].filter((e) => (e.innerText.trim() || e.getAttribute('aria-label')) === c.label)
    return all.filter(shown)[c.nth ?? 0]
  }
  const press = async (el) => {
    const o = {
      bubbles: true,
      cancelable: true,
      composed: true,
      pointerId: 1,
      pointerType: 'mouse',
      button: 0,
    }
    el.scrollIntoView({ block: 'nearest' })
    el.dispatchEvent(new PointerEvent('pointerdown', o))
    el.dispatchEvent(new PointerEvent('pointerup', o))
    el.click()
    await wait(500)
  }
  const ops = {
    go: async (c) => {
      location.hash = c.hash
      await wait(c.ms ?? 1500)
      return location.hash
    },
    click: async (c) => {
      const el = find(c)
      if (!el) return { missing: c }
      if (el.disabled) return { disabled: el.innerText }
      await press(el)
      return { ok: el.innerText.slice(0, 80) }
    },
    fill: async (c) => {
      const el = find(c)
      if (!el) return { missing: c }
      const p = Object.getPrototypeOf(el)
      Object.getOwnPropertyDescriptor(p, 'value').set.call(el, c.value)
      el.dispatchEvent(new Event('input', { bubbles: true }))
      el.dispatchEvent(new Event('change', { bubbles: true }))
      await wait(300)
      return el.value
    },
    text: async (c) => {
      const el = c.testid || c.sel ? find(c) : document.body
      return el ? el.innerText.slice(0, c.max ?? 6000) : { missing: c }
    },
    controls: async () =>
      [
        ...document.querySelectorAll(
          'button,a,input,select,[role=radio],[role=option],[role=combobox],[role=switch]',
        ),
      ]
        .filter(shown)
        .map(
          (e) =>
            `${e.tagName.toLowerCase()}${e.disabled ? '(off)' : ''} ${e.dataset.testid ?? ''} | ${(e.getAttribute('aria-label') ?? '') + ' ' + e.innerText.trim().replace(/\s+/g, ' ').slice(0, 60)}${'value' in e && e.value ? ' = ' + e.value.slice(0, 40) : ''}`,
        ),
    html: async (c) => find(c)?.outerHTML.slice(0, c.max ?? 3000) ?? null,
    snap: async () => window.__bench.snapshot,
    kept: async (c) => (c.key ? kept[c.key] : Object.keys(kept)),
    calls: async (c) => calls.slice(-(c.n ?? 40)),
    health: async () => ({
      errors: errors.splice(0),
      blocked,
      vis,
      w: innerWidth,
      h: innerHeight,
      now: Date.now(),
      state: document.visibilityState,
      focus: document.hasFocus(),
    }),
    beats: async (c) => ({
      beats: beats.filter((t) => t >= c.since),
      ticks: ticks.filter((t) => t >= c.since),
    }),
    wait: async (c) => {
      await wait(c.ms)
      return true
    },
    size: async (c) =>
      real('plugin:window|set_size', { label: 'main', value: { Logical: { width: c.w, height: c.h } } }),
    hold: async (c) => {
      const el = find(c)
      if (!el) return { missing: c }
      if (el.disabled) return { disabled: el.innerText }
      const o = {
        bubbles: true,
        cancelable: true,
        composed: true,
        pointerId: 1,
        pointerType: 'mouse',
        button: 0,
      }
      el.dispatchEvent(new PointerEvent('pointerdown', o))
      await wait(c.ms)
      el.dispatchEvent(new PointerEvent('pointerup', o))
      return { ok: true }
    },
    // Text wider than its box: `cut` ends without a sign, `ellipsis` ends in "…". Labels for screen
    // readers only (1 px boxes) are left out.
    overflow: async () => {
      const wide = [...document.querySelectorAll('#app *')].filter(
        (e) =>
          shown(e) &&
          e.clientWidth > 1 &&
          e.scrollWidth > e.clientWidth + 1 &&
          getComputedStyle(e).overflowX === 'hidden' &&
          e.innerText,
      )
      const texts = (ellipsis) =>
        wide
          .filter((e) => (getComputedStyle(e).textOverflow === 'ellipsis') === ellipsis)
          .map((e) => e.innerText.slice(0, 60))
      return { cut: texts(false), ellipsis: texts(true) }
    },
    invoke: async (c) => {
      try {
        return { ok: await window.__guard(c.cmd, c.args) }
      } catch (e) {
        return { error: e?.message ?? JSON.stringify(e) }
      }
    },
    // A key on the control itself, as a pilot's key press reaches it.
    key: async (c) => {
      const el = find(c)
      if (!el) return { missing: c }
      el.focus()
      for (let i = 0; i < (c.times ?? 1); i++) {
        el.dispatchEvent(new KeyboardEvent('keydown', { key: c.key, bubbles: true, cancelable: true }))
        el.dispatchEvent(new KeyboardEvent('keyup', { key: c.key, bubbles: true }))
        await wait(50)
      }
      return { ok: true }
    },
    minimize: async () => real('plugin:window|minimize', { label: 'main' }),
  }
  const base = '__BASE__',
    head = { 'x-bench': '__TOKEN__' }
  const loop = async () => {
    for (;;) {
      try {
        const r = await fetch(base + '/next', { headers: head })
        if (r.status !== 200) {
          await wait(300)
          continue
        }
        const c = await r.json()
        let out
        try {
          out = ops[c.op] ? await ops[c.op](c) : { unknown: c.op }
        } catch (e) {
          out = { failed: String(e?.message ?? JSON.stringify(e)) }
        }
        await fetch(base + '/done', {
          method: 'POST',
          headers: { ...head, 'x-id': String(c.id) },
          body: JSON.stringify(out ?? null),
        })
      } catch {
        await wait(1000)
      }
    }
  }
  loop()
})()
