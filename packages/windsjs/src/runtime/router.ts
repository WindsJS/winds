// The router for file-based pages. It matches the URL against the table the Vite plugin builds from
// src/pages, loads the page and its layouts, and replaces only what changed: shared layouts stay.
// shortcut: links and patterns are from the site root, so a `base` other than / is not supported; add it with SSR.
import { component, mount, State } from './internal.ts'

type Comp = (props: any) => Node | null
type Params = Record<string, string>
type Module = { default: Comp; load?: (ctx: { params: Params; url: URL; fetch: typeof fetch }) => unknown }
type Loader = () => Promise<Module>
/** A page, or the error page of a folder: its URL pattern, such as `/users/:id`, and its files. */
type Entry = { path: string; page: Loader; layouts: Loader[] }
/** Pages from the most specific pattern down; error pages from the deepest folder up. */
export type Table = { routes: Entry[]; errors: Entry[] }
type View = { url: URL; params: Params; layouts: Loader[]; comps: Comp[]; props: Record<string, unknown> }
type Match = (path: string) => Params | null

const here = () => new URL(location.href)
const url = /* @__PURE__ */ new State<URL | null>(null)
const params = /* @__PURE__ */ new State<Params>({})

/** The URL on screen. Markup that reads `route.path`, `route.params` or `route.query` follows it. */
export const route = {
  get path() {
    return (url.v ?? here()).pathname
  },
  get params() {
    return params.v
  },
  get query() {
    return (url.v ?? here()).searchParams
  },
}

let pages: Array<[Entry, Match]> = []
let errors: Array<[Entry, Match]> = []
/** Layouts on screen, and the outlet inside each one, where what it wraps goes. */
let shown: Loader[] = []
const outlets: State<Comp | null>[] = []
const root = /* @__PURE__ */ new State<Comp | null>(null)
/** The latest navigation; an older one that finishes later is dropped. */
let token = 0

/** `/users/:id` and `/docs/*path` as a function of the path; `prefix` matches a folder and below. */
function matcher(pattern: string, prefix = false): Match {
  const keys: string[] = []
  let re = ''
  for (const s of pattern.split('/').filter(Boolean)) {
    if (s[0] === ':' || s[0] === '*') keys.push(s.slice(1))
    re += s[0] === ':' ? '/([^/]+)' : s[0] === '*' ? '(?:/(.*))?' : '/' + encodeURI(s).replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  }
  const rx = new RegExp(`^${re}${prefix ? '(?:/|$)' : '/?$'}`)
  return (path) => {
    const m = rx.exec(path)
    return m && Object.fromEntries(keys.map((k, i) => [k, decodeURIComponent(m[i + 1] ?? '')]))
  }
}

/** The view for `to`, with its files loaded and its `load()` run. `null`: no page has that URL. */
async function resolve(to: URL): Promise<View | null> {
  for (const [entry, match] of pages) {
    const p = match(to.pathname)
    if (p) return view(entry, to, p).catch((e) => fail(to, e))
  }
  return null
}

async function view(entry: Entry, to: URL, p: Params, props?: Record<string, unknown>): Promise<View> {
  const mods = await Promise.all([...entry.layouts, entry.page].map((l) => l()))
  const data = props ?? (await mods[mods.length - 1].load?.({ params: p, url: to, fetch }))
  return { url: to, params: p, layouts: entry.layouts, comps: mods.map((m) => m.default), props: { ...p, ...(data as object) } }
}

/** The nearest `_error.winds` for `to`, with the `status` and `message` of `e`; a heading when there is none. */
async function fail(to: URL, e: any): Promise<View> {
  if (e?.status !== 404) console.error(e)
  const props = { status: e?.status ?? 500, message: e?.message ?? String(e) }
  const bare = { url: to, params: {}, layouts: [], comps: [Fallback], props }
  const found = errors.find(([, match]) => match(to.pathname))
  return found ? view(found[0], to, {}, props).catch(() => bare) : bare
}

function Fallback(p: { status: number; message: string }) {
  const h = document.createElement('h1')
  h.textContent = `${p.status} ${p.message}`
  return h
}

function show(v: View) {
  let k = 0
  while (k < v.layouts.length && v.layouts[k] === shown[k]) k++
  shown = v.layouts
  const at = k ? outlets[k - 1] : root
  // The old page goes first, so it never runs with the new URL.
  at.v = null
  url.v = v.url
  params.v = v.params
  at.v = build(v, k)
}

/** Layout `i` wrapping the rest of the view, down to the page. */
function build(v: View, i: number): Comp {
  const C = v.comps[i]
  if (i === v.comps.length - 1) return () => C(v.props)
  return () => {
    const inner = new State<Comp | null>(build(v, i + 1))
    outlets[i] = inner
    return C({ children: () => outlet(inner) })
  }
}

/** Where a swappable part goes. The separator keeps the first node of the range fixed. */
function outlet(s: State<Comp | null>): Node {
  const frag = document.createDocumentFragment()
  const anchor = document.createComment('')
  frag.append(document.createTextNode(''), anchor)
  component(anchor, () => s.v, undefined)
  return frag
}

/** Scrolls to `at`, else to the element the hash names, else to the top. */
function scroll(to: URL, at?: { x?: number; y?: number } | null) {
  const el = to.hash && document.getElementById(decodeURIComponent(to.hash.slice(1)))
  if (at?.x !== undefined) scrollTo(at.x, at.y ?? 0)
  else if (el) el.scrollIntoView()
  else scrollTo(0, 0)
}

/** Shows the page at `href` without a reload, once its `load()` is done. A URL with no page loads in full. */
export async function navigate(href: string, opts: { replace?: boolean } = {}): Promise<void> {
  const to = new URL(href, location.href)
  const mine = ++token
  const v = to.origin === location.origin ? await resolve(to) : null
  if (mine !== token) return
  if (!v) return location.assign(to.href)
  history.replaceState({ ...history.state, x: scrollX, y: scrollY }, '')
  // A link to the page on screen loads it again without a new history entry, as the browser does.
  history[opts.replace || to.href === location.href ? 'replaceState' : 'pushState']({}, '', to.href)
  show(v)
  scroll(to)
}

/** Shows the page at the current URL, then the scroll position it was left at. */
async function arrive(state: { x?: number; y?: number } | null) {
  const to = here()
  const mine = ++token
  const v = (await resolve(to)) ?? (await fail(to, { status: 404, message: 'Not found' }))
  if (mine !== token) return
  show(v)
  scroll(to, state)
}

function onclick(e: MouseEvent) {
  if (e.defaultPrevented || e.button || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return
  const a = (e.target as Element | null)?.closest?.('a[href]')
  const target = a?.getAttribute('target')
  if (!a || (target && target !== '_self') || a.hasAttribute('download') || /\bexternal\b/.test(a.getAttribute('rel') ?? '')) return
  const to = new URL(a.getAttribute('href')!, location.href)
  if (to.origin !== location.origin) return
  // A link to a spot on this page scrolls the way the browser does.
  if (to.pathname === location.pathname && to.search === location.search && to.hash) return
  e.preventDefault()
  navigate(to.href)
}

/** Renders the page at the current URL into `target` and takes over links and the back button. The generated entry calls it. */
export function start(table: Table, target: Element) {
  pages = table.routes.map((r) => [r, matcher(r.path)])
  errors = table.errors.map((r) => [r, matcher(r.path, true)])
  history.scrollRestoration = 'manual'
  // On window, so a handler that calls preventDefault() on a link runs first.
  addEventListener('click', onclick)
  addEventListener('popstate', (e) => {
    const to = here()
    if (to.pathname !== url.v?.pathname || to.search !== url.v.search) arrive(e.state)
  })
  mount(() => outlet(root), target)
  return arrive(history.state)
}
