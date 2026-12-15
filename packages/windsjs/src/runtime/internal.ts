// Runtime for compiled Winds components. Not a public API: the compiler emits these calls.
import { computed, effect, endBatch, getActiveSub, setActiveSub, signal, startBatch, trigger } from 'alien-signals'

export type Fn = () => void
type Render = (() => Node | null) | null | undefined
type Owner = Fn[] & { dead?: boolean }
type Range = { first: Node | null; last: Node | null; dispose: Fn } | null
type Sig<T> = { (): T; (v: T): void }

/** Disposers of the scope being rendered. */
let owner: Owner | null = null
/** User effects waiting for their nodes to be in the document. */
let pending: Fn[] | null = null

/** Registers `f` to run when the scope being rendered is disposed. */
export const own = (f: Fn) => {
  owner?.push(f)
}

export function untrack<T>(fn: () => T): T {
  const prev = setActiveSub(undefined)
  try {
    return fn()
  } finally {
    setActiveSub(prev)
  }
}

/** Runs `fn` untracked and returns its result with a disposer for everything it created. */
export function scope<T>(fn: () => T): [T, Fn] {
  const prev = owner
  const list: Owner = (owner = [])
  const dispose = () => {
    list.dead = true
    while (list.length) list.pop()!()
  }
  try {
    return [untrack(fn), dispose]
  } catch (e) {
    // What `fn` made before it threw stops with it.
    dispose()
    throw e
  } finally {
    owner = prev
  }
}

/** Runs `fn`, then the user effects it queued (the outermost call flushes). */
export function settle<T>(fn: () => T): T {
  if (pending) return fn()
  const queue: Fn[] = (pending = [])
  try {
    return fn()
  } finally {
    pending = null
    untrack(() => {
      for (const run of queue) run()
    })
  }
}

function batched<E>(h: (this: unknown, e: E) => void) {
  return function (this: unknown, e: E) {
    startBatch()
    try {
      h.call(this, e)
    } finally {
      endBatch()
    }
  }
}

// ── Reactivity ──────────────────────────────────────────────────────────────

const RAW = Symbol('raw')
const ITER = Symbol('iter')
const proxies = new WeakMap<object, object>()

// Each proxy has its own handler, which keeps a signal per key read through it: a read finds it without a lookup
// by object.
type Handler = ProxyHandler<any> & { d: Map<PropertyKey, Sig<number>> | undefined }

function track(h: Handler, k: PropertyKey) {
  // A read outside any effect has no one to notify, so it needs no signal.
  if (!getActiveSub()) return
  const m = (h.d ??= new Map())
  let s = m.get(k)
  if (!s) m.set(k, (s = signal(0) as Sig<number>))
  s()
}

function notify(h: Handler, k: PropertyKey) {
  const s = h.d?.get(k)
  if (s) s(untrack<number>(s) + 1)
}

const raw = (v: any) => (v !== null && typeof v === 'object' && v[RAW]) || v

// Array mutators read and write many keys: run them untracked, as one update.
const mutators: Record<string, Function> = {}
for (const m of ['push', 'pop', 'shift', 'unshift', 'splice', 'sort', 'reverse', 'fill', 'copyWithin']) {
  mutators[m] = function (this: unknown[], ...args: unknown[]) {
    startBatch()
    try {
      return untrack(() => (Array.prototype as any)[m].apply(this, args))
    } finally {
      endBatch()
    }
  }
}

const traps = {
  get(this: Handler, t: any, k: PropertyKey, r: unknown) {
    if (k === RAW) return t
    // `@for` reads ITER: it tracks the whole array, as one signal for all its items, and takes it raw.
    if (k === ITER) {
      track(this, ITER)
      return t
    }
    if (Array.isArray(t) && typeof k === 'string' && k in mutators) return mutators[k]
    const v = Reflect.get(t, k, r)
    if (typeof k === 'symbol') return v
    track(this, k)
    return proxy(v)
  },
  set(this: Handler, t: any, k: PropertyKey, v: unknown) {
    v = raw(v)
    const had = Object.prototype.hasOwnProperty.call(t, k)
    const old = t[k]
    const len = t.length
    const ok = Reflect.set(t, k, v)
    if (!had || !Object.is(old, v)) {
      startBatch()
      notify(this, k)
      // An array's ITER also stands for its items: @for tracks the whole array with it.
      if (!had || Array.isArray(t)) notify(this, ITER)
      if (Array.isArray(t) && t.length !== len) notify(this, 'length')
      endBatch()
    }
    return ok
  },
  deleteProperty(this: Handler, t: any, k: PropertyKey) {
    const had = Object.prototype.hasOwnProperty.call(t, k)
    const ok = Reflect.deleteProperty(t, k)
    if (had) {
      startBatch()
      notify(this, k)
      notify(this, ITER)
      endBatch()
    }
    return ok
  },
  has(this: Handler, t: any, k: PropertyKey) {
    track(this, k)
    return Reflect.has(t, k)
  },
  ownKeys(this: Handler, t: any) {
    track(this, ITER)
    return Reflect.ownKeys(t)
  },
}

/** Deep-reactive view of plain objects and arrays; other values are returned as they are. */
export function proxy<T>(v: T): T {
  if (v === null || typeof v !== 'object' || (v as any)[RAW]) return v
  const proto = Object.getPrototypeOf(v)
  if (proto !== Object.prototype && proto !== Array.prototype && proto !== null) return v
  let p = proxies.get(v)
  if (!p) proxies.set(v, (p = new Proxy(v, { ...traps, d: undefined } as Handler)))
  return p as T
}

export class State<T> {
  #s: Sig<T>
  constructor(v: T) {
    this.#s = signal(proxy(v)) as Sig<T>
  }
  get v(): T {
    return this.#s()
  }
  set v(x: T) {
    this.#s(proxy(x))
  }
}

export class Derived<T> {
  #c: () => T
  constructor(fn: () => T) {
    this.#c = computed(fn)
  }
  get v(): T {
    return this.#c()
  }
}

/** `state x = 0`: a value that is never an object, so it needs no proxy. */
export class Cell<T> {
  #s: Sig<T>
  constructor(v: T) {
    this.#s = signal(v) as Sig<T>
  }
  get v(): T {
    return this.#s()
  }
  set v(x: T) {
    this.#s(x)
  }
}

/** `state x = v`. In dev, `name` lets a hot update give the new version the old value. */
export const state = <T>(v?: T, name?: string): State<T> => keep(State, v, name)
/** `state x = 0`, `= ''` or `= false`, with no type: a state the compiler knows holds no object. */
export const cell = <T>(v?: T, name?: string): Cell<T> => keep(Cell, v, name)

function keep<S extends { v: unknown }>(Kind: new (v: any) => S, v: unknown, name?: string): S {
  if (!states || name === undefined) return new Kind(v)
  let key = name
  for (let i = 1; states.has(key); i++) key = `${name}#${i}`
  const s = new Kind(restore?.has(key) ? restore.get(key) : v)
  states.set(key, s)
  return s
}
export const derived = <T>(fn: () => T) => new Derived(fn)

export function render_effect(fn: () => void | Fn) {
  own(effect(fn))
}

/** `effect { … }`: runs once the component is in the document, then on every change. */
export function user_effect(fn: () => void | Fn) {
  const o = owner
  const run = () => {
    if (o?.dead) return
    const stop = untrack(() => effect(fn))
    o?.push(stop)
  }
  if (pending) pending.push(run)
  else run()
}

// ── Props ───────────────────────────────────────────────────────────────────

/** A prop: the parent's value, which the child may override until the parent changes it. */
export function prop<T>(p: any, k: string, d?: T) {
  const local = signal(undefined) as Sig<[unknown, T] | undefined>
  const parent = (): T => {
    const v = p[k]
    return v === undefined ? (d as T) : v
  }
  return {
    get v(): T {
      const pv = parent()
      const o = local()
      return o && Object.is(o[0], pv) ? o[1] : pv
    },
    set v(x: T) {
      if (Object.getOwnPropertyDescriptor(p, k)?.set) p[k] = x
      else local([untrack(parent), x])
    },
  }
}

/** `prop ...rest`: every prop not declared by name. */
export function rest(p: any, exclude: string[]) {
  const hidden = (k: PropertyKey) => typeof k === 'string' && exclude.includes(k)
  return new Proxy(p, {
    get: (t, k) => (hidden(k) ? undefined : t[k]),
    has: (t, k) => !hidden(k) && k in t,
    ownKeys: (t) => Reflect.ownKeys(t).filter((k) => !hidden(k)),
    getOwnPropertyDescriptor: (t, k) => (hidden(k) ? undefined : Reflect.getOwnPropertyDescriptor(t, k)),
  })
}

/** Props with spreads: later sources win. A function source is a spread, read on access. */
export function merge(...sources: any[]) {
  const get = (s: any) => (typeof s === 'function' ? s() : s) ?? {}
  const find = (k: PropertyKey) => {
    for (let i = sources.length - 1; i >= 0; i--) {
      const s = get(sources[i])
      if (k in s) return s
    }
  }
  return new Proxy(
    {},
    {
      get: (_, k) => find(k)?.[k],
      set: (_, k, v) => {
        const s = find(k)
        if (s) s[k] = v
        return true
      },
      has: (_, k) => find(k) !== undefined,
      ownKeys: () => [...new Set(sources.flatMap((s) => Reflect.ownKeys(get(s))))],
      getOwnPropertyDescriptor: (_, k) => {
        const s = find(k)
        if (!s) return undefined
        const d = Reflect.getOwnPropertyDescriptor(s, k) ?? { value: s[k], writable: true }
        return { ...d, enumerable: true, configurable: true }
      },
    },
  )
}

// ── Hydration hooks ─────────────────────────────────────────────────────────
// hydrate.ts plugs in here while it runs, so that the DOM helpers take the server's nodes instead of making their own;
// a bundle that never hydrates leaves it out.

export type Hydrator = {
  child(n: Node, text?: boolean): Node
  next(n: Node, k: number, text?: boolean): Node
  claim(root: Node, flags: number): Node
  at<T>(anchor: Node, fn: () => T): T
  adopt(parent: Node, arr: unknown[], keys: unknown[], render: any): Item[]
}

let H: Hydrator | null = null

/** Sets the hydrator in use, or none; returns the one before. */
export function hydration(h: Hydrator | null) {
  const prev = H
  H = h
  return prev
}

/** Runs `fn` for the block that ends at `anchor`: while hydrating, its first run takes the server's nodes. */
const at = <T>(anchor: Node, fn: () => T): T => (H ? H.at(anchor, fn) : fn())

/** The first child of `n`. `text`: it is dynamic text. */
export const child = (n: Node, text?: boolean): Node => (H ? H.child(n, text) : n.firstChild!)

/** The `k`-th node after `n`. `text`: it is dynamic text. */
export function next(n: Node, k = 1, text?: boolean): Node {
  if (H) return H.next(n, k, text)
  let p = n
  while (k--) p = p.nextSibling!
  return p
}

// ── DOM ─────────────────────────────────────────────────────────────────────

/** Flags: 1 = one root element, 2 = SVG content. */
export function template(html: string, flags = 0): () => Node {
  let root: Node | undefined
  return () => {
    if (!root) {
      const t = document.createElement('template')
      t.innerHTML = flags & 2 ? `<svg>${html}</svg>` : html
      root = flags & 2 ? t.content.firstChild! : t.content
    }
    if (H) return H.claim(root, flags)
    if (flags & 1) return root.firstChild!.cloneNode(true)
    if (flags & 2) {
      const f = document.createDocumentFragment()
      for (let n = root.firstChild; n; n = n.nextSibling) f.appendChild(n.cloneNode(true))
      return f
    }
    return root.cloneNode(true)
  }
}

export const s = (v: unknown) => (v == null ? '' : v)

export function text(node: Text, fn: () => unknown) {
  let prev: string | undefined
  render_effect(() => {
    const v = fn()
    const s = v == null ? '' : String(v)
    // A re-run that leaves the value as it was writes nothing; `selector` relies on it.
    if (s !== prev) node.nodeValue = prev = s
  })
}

/** Unlike any value, so the first run always writes. */
const NONE = {}

const PROPS = new Set(['value', 'checked', 'selected', 'indeterminate', 'muted', 'innerHTML', 'textContent', 'innerText'])

function set_attr(el: any, name: string, v: unknown) {
  if (PROPS.has(name)) {
    if (name === 'value') {
      el.__value = v
      el.value = v == null ? '' : v
    } else el[name] = v
  } else if (v == null || v === false) el.removeAttribute(name)
  else el.setAttribute(name, v === true ? '' : String(v))
}

export function attr(el: Element, name: string, fn: () => unknown) {
  let prev: unknown = NONE
  render_effect(() => {
    const v = fn()
    // Setting `src` again reloads an iframe or restarts a video, even to the same value.
    if (v !== prev) set_attr(el, name, (prev = v))
  })
}

export function class_str(v: unknown): string {
  if (!v) return ''
  if (typeof v === 'string') return v
  if (Array.isArray(v)) return v.map(class_str).filter(Boolean).join(' ')
  if (typeof v === 'object') return Object.keys(v).filter((k) => (v as any)[k]).join(' ')
  return String(v)
}

function set_class(el: Element, v: unknown, hash?: string) {
  const c = class_str(v)
  el.setAttribute('class', hash ? (c ? `${c} ${hash}` : hash) : c)
}

/** `class={…}`: a string, an array, or an object of `name: condition`. */
export function cls(el: Element, fn: () => unknown, hash?: string) {
  let prev: string | undefined
  render_effect(() => {
    const v = class_str(fn())
    // Most re-runs in a list leave the class as it was: selecting one row re-runs every row.
    if (v !== prev) set_class(el, (prev = v), hash)
  })
}

const kebab = (k: string) => (k.startsWith('--') ? k : k.replace(/[A-Z]/g, (m) => '-' + m.toLowerCase()))

/** A style object as CSS text. */
export const style_str = (v: object) =>
  Object.entries(v)
    .filter(([, x]) => x != null && x !== false)
    .map(([k, x]) => `${kebab(k)}:${x}`)
    .join(';')

function set_style(el: HTMLElement, v: unknown) {
  if (v && typeof v === 'object') el.style.cssText = style_str(v)
  else if (v == null || v === false) el.removeAttribute('style')
  else el.setAttribute('style', String(v))
}

/** `style={…}`: a string or an object (camelCase keys allowed). */
export function style(el: HTMLElement, fn: () => unknown) {
  let prev: unknown = NONE
  render_effect(() => {
    let v = fn()
    // An object is new on each run: its CSS text is what can stay the same.
    if (v && typeof v === 'object') v = style_str(v)
    if (v !== prev) set_style(el, (prev = v))
  })
}

/** `{...props}` on an element. */
export function spread(el: Element, fn: () => Record<string, unknown>, hash?: string) {
  let prev: Record<string, unknown> = {}
  const apply = (k: string, v: unknown) => {
    if (k === 'children') return
    if (k === 'class') set_class(el, v, hash)
    else if (k === 'style') set_style(el as HTMLElement, v)
    else if (/^on[a-z]/i.test(k)) (el as any)[k.toLowerCase()] = typeof v === 'function' ? batched(v as Fn) : null
    else set_attr(el, k, v)
  }
  render_effect(() => {
    const next = { ...fn() }
    for (const k in prev) if (!(k in next)) apply(k, undefined)
    for (const k in next) apply(k, next[k])
    prev = next
  })
}

export function on(el: EventTarget, type: string, h: (e: Event) => void, opts?: AddEventListenerOptions) {
  el.addEventListener(type, batched(h), opts)
}

/** A listener on `window` or `document`, removed with the component. */
export function listen(target: EventTarget, type: string, h: (e: Event) => void) {
  const f = batched(h)
  target.addEventListener(type, f)
  own(() => target.removeEventListener(type, f))
}

/** `<head>`: its nodes go first in the document's head, so a page's title wins over its layout's, and leave with the component. */
export function head(render: () => Node | null) {
  // Its nodes are always new: hydrate() removed the server's.
  const was = hydration(null)
  try {
    const r = insert(document.head, document.head.firstChild, render)
    own(() => remove(r))
  } finally {
    H = was
  }
}

/** One document listener per event type; it calls `node.$$type` from the target up. */
export function delegate(events: string[]) {
  if (typeof document === 'undefined') return
  // Kept on the document so that two copies of the runtime on one page do not both run a handler.
  const done: Set<string> = ((document as any).$$delegated ??= new Set())
  for (const type of events) {
    if (done.has(type)) continue
    done.add(type)
    document.addEventListener(type, dispatch)
  }
}

function dispatch(e: Event) {
  const key = '$$' + e.type
  let node = e.target as any
  Object.defineProperty(e, 'currentTarget', { configurable: true, get: () => node })
  startBatch()
  try {
    while (node && !e.cancelBubble) {
      node[key]?.call(node, e)
      node = node.parentNode
    }
  } finally {
    endBatch()
    delete (e as any).currentTarget
  }
}

// ── Bindings ────────────────────────────────────────────────────────────────

const val = (o: any) => ('__value' in o ? o.__value : o.value)

/** `bind={x}`: picks value, checked, group, number or select from the element. */
export function bind(el: any, get: () => any, set: (v: any) => void) {
  const type = el.type
  if (el.tagName === 'SELECT') {
    render_effect(() => {
      const v = get()
      for (const o of el.options) o.selected = el.multiple ? Array.isArray(v) && v.includes(val(o)) : Object.is(val(o), v)
    })
    el.addEventListener('change', () => {
      set(el.multiple ? [...el.selectedOptions].map(val) : el.selectedOptions[0] && val(el.selectedOptions[0]))
    })
  } else if (type === 'checkbox') {
    render_effect(() => {
      const v = get()
      el.checked = Array.isArray(v) ? v.includes(val(el)) : !!v
    })
    el.addEventListener('change', () => {
      const v = untrack(get)
      if (!Array.isArray(v)) set(el.checked)
      else set(el.checked ? [...v, val(el)] : v.filter((x) => !Object.is(x, val(el))))
    })
  } else if (type === 'radio') {
    render_effect(() => {
      el.checked = Object.is(get(), val(el))
    })
    el.addEventListener('change', () => el.checked && set(val(el)))
  } else if (type === 'file') {
    el.addEventListener('change', () => set(el.files))
  } else {
    const num = type === 'number' || type === 'range'
    const read = () => (num ? (el.value === '' ? null : +el.value) : el.value)
    render_effect(() => {
      const v = get()
      // Leave the input alone while it already means `v` (keeps "1." while typing).
      if (num ? !Object.is(read(), v ?? null) : el.value !== (v ?? '')) el.value = v ?? ''
    })
    el.addEventListener('input', () => set(read()))
  }
}

/** `bind:open={x}` and other element properties. */
export function bind_prop(el: any, name: string, get: () => unknown, set: (v: unknown) => void) {
  render_effect(() => {
    const v = get()
    if (el[name] !== v) el[name] = v
  })
  for (const type of ['input', 'change', 'toggle', 'close']) el.addEventListener(type, () => set(el[name]))
}

// ── Blocks ──────────────────────────────────────────────────────────────────

export function insert(parent: Node, before: Node | null, render: Render): Range {
  if (!render) return null
  const [node, dispose] = scope(render)
  let first: Node | null = null
  let last: Node | null = null
  if (node) {
    const frag = node.nodeType === 11
    first = frag ? node.firstChild : node
    last = frag ? node.lastChild : node
    // While hydrating, the nodes are the server's and already in place.
    if (!H) parent.insertBefore(node, before)
  }
  return { first, last, dispose }
}

export function remove(r: Range) {
  if (!r) return
  r.dispose()
  let n = r.first
  while (n) {
    const next: Node | null = n === r.last ? null : n.nextSibling
    ;(n as ChildNode).remove()
    n = next
  }
}

function move(r: Range, before: Node) {
  let n = r?.first ?? null
  while (n) {
    const next: Node | null = n === r!.last ? null : n.nextSibling
    before.parentNode!.insertBefore(n, before)
    n = next
  }
}

/** Shows what `get` returns before `anchor`, replacing it whenever that changes. */
function swap(anchor: Node, get: () => Render) {
  let cur: Range = null
  render_effect(() => {
    const r = get()
    untrack(() =>
      settle(() =>
        at(anchor, () => {
          remove(cur)
          cur = insert(anchor.parentNode!, anchor, r)
        }),
      ),
    )
  })
  own(() => cur?.dispose())
}

/** `@if` and `@switch`: `index` picks the branch, -1 for none. */
export function if_block(anchor: Node, index: () => number, branches: Render[]) {
  const i = computed(index)
  swap(anchor, () => branches[i()])
}

/** `@render snippet(args)`: arguments are passed as getters. */
export function render(anchor: Node, callee: () => any, args: Array<() => unknown>) {
  swap(anchor, () => {
    const f = callee()
    return f && (() => f(...args))
  })
}

/** `<Comp />` where `Comp` is reactive. */
export function component(anchor: Node, get: () => any, props: unknown) {
  swap(anchor, () => {
    const C = get()
    return C && (() => C(props))
  })
}

/** `<slot />`: the parent's children, or the fallback. */
export function slot(anchor: Node, children: Render, fallback?: Render) {
  const f = children ?? fallback
  at(anchor, () => {
    const node = f && f()
    if (node && !H) anchor.parentNode!.insertBefore(node, anchor)
  })
}

/** `<Comp />`: its nodes take the place of `anchor`. */
export function replace(anchor: ChildNode, render: () => Node) {
  at(anchor, () => {
    const node = render()
    if (!H) anchor.replaceWith(node)
  })
}

export function await_block(anchor: Node, promise: () => unknown, pending: Render, then: any, fail: any) {
  let cur: Range = null
  let token = 0
  const show = (r: Render) =>
    untrack(() =>
      settle(() =>
        at(anchor, () => {
          remove(cur)
          cur = insert(anchor.parentNode!, anchor, r)
        }),
      ),
    )
  render_effect(() => {
    const p: any = promise()
    const t = ++token
    if (p && typeof p.then === 'function') {
      show(pending)
      p.then(
        (v: unknown) => t === token && show(then && (() => then(new State(v)))),
        (e: unknown) => t === token && show(fail && (() => fail(new State(e)))),
      )
    } else show(then && (() => then(new State(p))))
  })
  own(() => {
    token++
    cur?.dispose()
  })
}

export type Item = { k: unknown; item: State<unknown>; index: State<number> | null; r: Range; o: number }
type Key = ((item: any, index: number) => unknown) | null

/** `x === item.id` in a `@for` keyed by `item.id`, where `x` is a state from outside it. Rows read `x` through `v`,
 * untracked, so a change of `x` re-runs only the rows whose key is its old or its new value, not every row. */
export type Selector<T = unknown> = { readonly v: T; rows?: () => Item[]; key?: Key }

export function selector<T>(source: () => T): Selector<T> {
  let last: unknown
  const sel: Selector<T> = {
    get v() {
      return untrack(source)
    },
  }
  render_effect(() => {
    const a = raw(last)
    const b = raw((last = source()))
    const rows = sel.rows
    if (rows && a !== b)
      untrack(() => {
        // The key is read again, not taken from the item: a row whose key was changed in place is still found.
        const hit = rows().filter((it, i) => {
          const x = raw(it.item.v)
          const k = sel.key ? raw(sel.key(x, i)) : x
          return k === a || k === b
        })
        if (hit.length) trigger(() => hit.forEach((it) => it.item.v))
      })
  })
  return sel
}

/** Indices (into `a`) of a longest increasing run of `a`, ignoring negative entries. */
function lis(a: number[]): Set<number> {
  const prev = a.slice()
  const tails: number[] = []
  for (let i = 0; i < a.length; i++) {
    if (a[i] < 0) continue
    let lo = 0
    let hi = tails.length
    while (lo < hi) {
      const m = (lo + hi) >> 1
      if (a[tails[m]] < a[i]) lo = m + 1
      else hi = m
    }
    if (lo > 0) prev[i] = tails[lo - 1]
    tails[lo] = i
  }
  const out = new Set<number>()
  for (let n = tails.length, i = tails[n - 1]; n-- > 0; i = prev[i]) out.add(i)
  return out
}

/** `@for`: keyed list. Without a key the item itself is the key. */
export function each(
  anchor: Node,
  list: () => unknown,
  key: Key,
  render: ((item: State<any>, index: State<number>) => Node | null) | null,
  empty?: Render,
  sels?: Selector[],
) {
  let items: Item[] = []
  let fallback: Range = null
  for (const s of sels ?? []) {
    s.rows = () => items
    s.key = key
  }
  render_effect(() => {
    const value = list()
    // A state array is tracked as one signal, and its keys are read untracked, instead of a signal per item.
    const t = value != null && (value as any)[ITER]
    const arr: unknown[] = Array.isArray(t) ? t.slice() : value == null ? [] : Array.from(value as ArrayLike<unknown>)
    // An array may hold an object or its proxy: both are the same key.
    const keys = arr.map(key ? (x, i) => raw(key(x, i)) : raw)
    untrack(() =>
      settle(() =>
        at(anchor, () => {
          startBatch()
          try {
            items = H ? H.adopt(anchor.parentNode!, arr, keys, render) : reconcile(anchor, items, arr, keys, render)
          } finally {
            endBatch()
          }
          if (arr.length) {
            remove(fallback)
            fallback = null
          } else if (!fallback) fallback = insert(anchor.parentNode!, anchor, empty)
        }),
      ),
    )
  })
  own(() => {
    for (const it of items) it.r?.dispose()
    fallback?.dispose()
  })
}

function reconcile(anchor: Node, old: Item[], arr: unknown[], keys: unknown[], render: any): Item[] {
  const parent = anchor.parentNode!
  const next: Item[] = new Array(arr.length)
  // A body without `index i` takes one parameter, and its items get no index state.
  const indexed = render?.length > 1
  const reuse = (it: Item, i: number) => {
    it.item.v = arr[i]
    if (it.index) it.index.v = i
    next[i] = it
  }
  // Items that keep their place at the start and at the end stay as they are; only the middle is matched.
  let start = 0
  let oldEnd = old.length
  let end = arr.length
  while (start < oldEnd && start < end && old[start].k === keys[start]) reuse(old[start], start++)
  while (start < oldEnd && start < end && old[oldEnd - 1].k === keys[end - 1]) reuse(old[--oldEnd], --end)
  const make = (i: number): Item => ({ k: keys[i], item: new State(arr[i]), index: indexed ? new State(i) : null, r: null, o: -1 })
  let gone: Item[]
  // Whether every item in the middle is new.
  let fresh = true
  if (start === end || start === oldEnd) {
    // Only removals or only additions in the middle: nothing to match by key.
    gone = old.slice(start, oldEnd)
    for (let i = start; i < end; i++) next[i] = make(i)
  } else {
    const pool = new Map<unknown, Item[]>()
    for (let i = start; i < oldEnd; i++) {
      const it = old[i]
      it.o = i
      const q = pool.get(it.k)
      if (q) q.push(it)
      else pool.set(it.k, [it])
    }
    for (let i = start; i < end; i++) {
      const it = pool.get(keys[i])?.shift()
      if (it) {
        reuse(it, i)
        fresh = false
      } else next[i] = make(i)
    }
    gone = [...pool.values()].flat()
  }
  const first = gone.length === old.length && old[0]?.r?.first
  if (first && parent.firstChild === first && parent.lastChild === anchor) {
    // Every item goes and the list fills its parent: clearing the parent at once is much faster.
    for (const it of gone) it.r?.dispose()
    parent.textContent = ''
    parent.appendChild(anchor)
  } else for (const it of gone) remove(it.r)
  let before: Node = next.slice(end).find((it) => it.r?.first)?.r!.first ?? anchor
  if (fresh && render && end > start) {
    // New items are built in a fragment and put in the page at once: much faster than one at a time.
    const frag = document.createDocumentFragment()
    for (let i = start; i < end; i++) {
      const it = next[i]
      it.r = insert(frag, null, () => render(it.item, it.index))
    }
    parent.insertBefore(frag, before)
    return next
  }
  const keep = lis(next.slice(start, end).map((it) => it.o))
  for (let i = end - 1; i >= start; i--) {
    const it = next[i]
    if (it.o < 0) it.r = render && insert(parent, before, () => render(it.item, it.index))
    else if (!keep.has(i - start)) move(it.r, before)
    if (it.r?.first) before = it.r.first
  }
  return next
}

// ── Hot updates (dev) ───────────────────────────────────────────────────────

type Comp = (props: any) => Node | null
type Hot = { fn: Comp; wrap: Comp; live: Set<Fn> }

const hot = new Map<string, Hot>()
/** States of the hot instance being rendered, by name. */
let states: Map<string, { v: unknown }> | null = null
/** Values those states start with instead of their initial ones. */
let restore: Map<string, unknown> | null = null

/** Dev: `fn` as a stable wrapper. A new version of file `id` re-renders each mounted instance in place. */
export function hmr(id: string, fn: Comp): Comp {
  const known = hot.get(id)
  if (known) {
    known.fn = fn
    // An instance inside another one is replaced, not updated, when the outer one re-renders.
    for (const update of [...known.live]) if (known.live.has(update)) update()
    return known.wrap
  }
  const h: Hot = { fn, wrap: (props) => instance(h, props), live: new Set() }
  hot.set(id, h)
  return h.wrap
}

/** One instance between two stable comments, so the ranges around it stay valid. */
function instance(h: Hot, props: any): Node {
  const start = document.createComment('')
  const end = document.createComment('')
  const frag = document.createDocumentFragment()
  frag.append(start, end)
  let cur: Range = null
  let mine = new Map<string, { v: unknown }>()
  const show = (values: Map<string, unknown> | null) => {
    const prev = [states, restore] as const
    states = mine = new Map()
    restore = values
    try {
      cur = insert(end.parentNode!, end, () => h.fn(props))
    } finally {
      ;[states, restore] = prev
    }
  }
  const update = () => {
    const values = new Map(untrack(() => [...mine].map(([k, s]) => [k, s.v] as const)))
    remove(cur)
    cur = null
    settle(() => show(values))
  }
  // Added before the instances inside it, so an update reaches the outer one first and skips the rest.
  h.live.add(update)
  own(() => {
    h.live.delete(update)
    cur?.dispose()
  })
  show(null)
  if (!H) return frag
  // The server's nodes stay in place, and the comments go around them.
  const { first, last } = cur!
  first!.parentNode!.insertBefore(start, first)
  last!.parentNode!.insertBefore(end, last!.nextSibling)
  return { nodeType: 11, firstChild: start, lastChild: end } as unknown as Node
}

// ── Stores ──────────────────────────────────────────────────────────────────

/** Dev: the states of each store file by name, and the disposer of its effects. */
const stores = new Map<string, [Map<string, { v: unknown }>, Fn]>()

/** A store: what `make` returns. Its effects run once its top level has run, and no component owns them.
 *  Dev: `id` names its file, so a new version starts from the old one's values and stops its effects. */
export function store<T>(make: () => T, id?: string): T {
  const old = id === undefined ? undefined : stores.get(id)
  const prev = [states, restore] as const
  const mine = new Map<string, { v: unknown }>()
  states = id === undefined ? null : mine
  restore = old ? new Map(untrack(() => [...old[0]].map(([k, s]) => [k, s.v] as const))) : null
  try {
    const [members, dispose] = settle(() => scope(make))
    // Stopped once the new version exists, so an error in it leaves the old one running.
    old?.[1]()
    if (id !== undefined) stores.set(id, [mine, dispose])
    return members
  } finally {
    ;[states, restore] = prev
  }
}

// ── Mount ───────────────────────────────────────────────────────────────────

/** Renders `Comp` at the end of `target`. Returns a function that removes it. */
export function mount(Comp: (props: any) => Node, target: Node, props: Record<string, unknown> = {}): Fn {
  const r = settle(() => insert(target, null, () => Comp(props)))
  return () => remove(r)
}
