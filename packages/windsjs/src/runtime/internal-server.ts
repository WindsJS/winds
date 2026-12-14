// Runtime for components compiled for the server: each one returns its HTML as a string. Not a public API.
// A block is written between <!--[--> and <!--]-->, and each list item after <!---->: hydrate() reads them.
import { class_str, style_str } from './internal.ts'

export { cell, merge, prop, rest, state } from './internal.ts'

type Html = (() => string) | null | undefined
type Render = { stores: Map<unknown, unknown>; head: string[] }

/** The render in progress: its stores and what its `<head>` blocks add. */
let current: Render | null = null

function now(): Render {
  if (!current) throw new Error('winds: a store or <head> was used outside of a server render.')
  return current
}

/** Runs `fn` with stores of its own, and returns its HTML with what its `<head>` blocks add. */
export function ssr(fn: () => string): { html: string; head: string } {
  const prev = current
  const r: Render = (current = { stores: new Map(), head: [] })
  try {
    return { html: fn(), head: r.head.join('') }
  } finally {
    current = prev
  }
}

/** Nothing changes while a page renders on the server, so a derived is worked out once, at its first read. */
export function derived<T>(fn: () => T): { readonly v: T } {
  // Not a computed: one would subscribe to the router's signals, which live as long as the server, and never be freed.
  let done = false
  let v: T
  return {
    get v() {
      if (!done) {
        v = fn()
        done = true
      }
      return v
    },
  }
}

const ESC: Record<string, string> = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }
const esc = (s: string) => s.replace(/[&<>"]/g, (c) => ESC[c])

/** Dynamic text, escaped; nothing for null and undefined, as on the client. */
export const t = (v: unknown) => (v == null ? '' : esc(String(v)))
export const s = (v: unknown) => (v == null ? '' : v)

export const attr = (name: string, v: unknown) =>
  v == null || v === false ? '' : v === true ? ` ${name}` : ` ${name}="${esc(String(v))}"`

export function cls(v: unknown, hash?: string) {
  const c = class_str(v)
  return attr('class', hash ? (c ? `${c} ${hash}` : hash) : c)
}

export const style = (v: unknown) => attr('style', v && typeof v === 'object' ? style_str(v) : v)

/** Properties the client sets that are no attribute. */
const SKIP = new Set(['children', 'innerHTML', 'textContent', 'innerText', 'indeterminate'])

/** `{...props}` on an element. */
export function spread(props: Record<string, unknown>, hash?: string) {
  let out = ''
  let classed = false
  for (const k in props) {
    const v = props[k]
    // A name with a space, a quote, `>`, `/` or `=` would write markup of its own; the client cannot set one either.
    if (SKIP.has(k) || /^on[a-z]/i.test(k) || /[\s"'>/=]/.test(k) || typeof v === 'function') continue
    if (k === 'class') classed = true
    out += k === 'class' ? cls(v, hash) : k === 'style' ? style(v) : attr(k, v)
  }
  return classed || !hash ? out : out + cls('', hash)
}

/** `bind={x}` on an input of type `type`, whose `value` attribute is `value`. */
export function bound(type: string, value: unknown, x: unknown) {
  if (type === 'checkbox') return (Array.isArray(x) ? x.includes(value ?? 'on') : x) ? ' checked' : ''
  if (type === 'radio') return Object.is(x, value ?? 'on') ? ' checked' : ''
  return type === 'file' ? '' : attr('value', x ?? '')
}

export const if_block = (index: () => number, branches: Html[]) => branches[index()]?.() ?? ''

export function each(list: () => unknown, _key: unknown, render: ((item: any, index: any) => string) | null, empty?: Html) {
  const v = list()
  const arr = v == null ? [] : Array.from(v as ArrayLike<unknown>)
  if (!arr.length) return empty?.() ?? ''
  return arr.map((x, i) => '<!---->' + (render?.({ v: x }, { v: i }) ?? '')).join('')
}

/** A promise renders the pending branch, as the browser shows it first; any other value renders `then`. */
export function await_block(get: () => unknown, pending: Html, then: ((v: any) => string) | null) {
  const p: any = get()
  if (!p || typeof p.then !== 'function') return then?.({ v: p }) ?? ''
  // Nobody waits for it here; a rejection must not stop the server.
  p.then(undefined, () => {})
  return pending?.() ?? ''
}

export function render(callee: () => any, args: Array<() => unknown>) {
  const f = callee()
  return f ? f(...args) : ''
}

export function component(get: () => any, props: unknown) {
  const C = get()
  return C ? C(props) : ''
}

export const slot = (children: Html, fallback?: Html) => (children ?? fallback)?.() ?? ''

/** `<head>`: an inner component's content goes first, as on the client, so a page's title wins over its layout's. */
export function head(fn: () => string) {
  now().head.unshift(fn())
}

export const user_effect = () => {}

/** A store: one per render, made when the render first reads it, so no request sees another's data. */
export function store<T extends object>(make: () => T): T {
  const get = (): any => {
    const { stores } = now()
    if (!stores.has(make)) stores.set(make, make())
    return stores.get(make)
  }
  return new Proxy({} as T, {
    get: (_, k) => get()[k],
    set: (_, k, v) => Reflect.set(get(), k, v),
    has: (_, k) => k in get(),
    ownKeys: () => Reflect.ownKeys(get()),
    getOwnPropertyDescriptor: (_, k) => Reflect.getOwnPropertyDescriptor(get(), k),
  })
}
