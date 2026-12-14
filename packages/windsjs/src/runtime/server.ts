// Server rendering: a component, or the page at a request's URL, as HTML that hydrate() takes over in the browser.
import { ssr, t } from './internal-server.ts'
import { Fallback, fail, params, resolve, type Table, url, use, type View } from './router.ts'

type Comp = (props: any) => string

/** `Comp` as HTML for `hydrate()`, and the HTML its `<head>` blocks add. Each call has stores of its own. */
export function render(Comp: Comp, props: Record<string, unknown> = {}) {
  const r = ssr(() => `<!--[-->${Comp(props)}<!--]-->`)
  return { html: r.html, head: r.head && `<!--[-->${r.head}<!--]-->` }
}

/** Where a layout's content goes: the nodes of the browser's outlet. */
const outlet = (inner: () => string) => `<!----><!--[-->${inner()}<!--]-->`

/** Layout `i` wrapping the rest of the view, down to the page. */
function build(v: View, i: number): () => string {
  const C: Comp = v.comps[i] === Fallback ? (p) => `<h1>${t(`${p.status} ${p.message}`)}</h1>` : v.comps[i]
  if (i === v.comps.length - 1) return () => C(v.props)
  return () => C({ children: () => outlet(build(v, i + 1)) })
}

/** Renders the page at a request's URL into `template`, the app's index.html. The generated server module calls it. */
export function handler(table: Table) {
  use(table)
  return async (request: Request, template: string): Promise<Response> => {
    const to = new URL(request.url)
    // load() fetches relative to the page, as in the browser.
    const f = ((input: any, init?: RequestInit) => fetch(typeof input === 'string' ? new URL(input, to) : input, init)) as typeof fetch
    const v = (await resolve(to, undefined, f)) ?? (await fail(to, { status: 404, message: 'Not found' }))
    // Nothing awaits between here and the end of the render, so no other request sees this URL.
    url.v = v.url
    params.v = v.params
    const { html, head } = render(() => outlet(build(v, 0)))
    const data = { url: to.pathname + to.search, ...(v.status ? { error: v.props } : { props: v.props }) }
    const body = page(template, html, head, JSON.stringify(data).replace(/</g, '\\u003c'))
    return new Response(body, { status: v.status ?? 200, headers: { 'content-type': 'text/html; charset=utf-8' } })
  }
}

/** `template` with the page in its app element, its head content, and the data the browser starts from. */
function page(template: string, html: string, head: string, data: string) {
  const app = /<div[^>]*\bid="app"[^>]*>/
  let out = template.replace(app.test(template) ? app : /<body[^>]*>/, (m) => m + html)
  if (head.includes('<title')) out = out.replace(/<title>[\s\S]*?<\/title>/, '')
  return out
    .replace('</head>', () => head + '</head>')
    .replace('</body>', () => `<script type="application/json" id="winds-data">${data}</script></body>`)
}
