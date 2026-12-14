// File-based routing on the build side: the pages in src/pages as the table the router matches URLs
// against, and the entry module that starts the router in the browser.
import { existsSync, readdirSync } from 'node:fs'
import path from 'node:path'
import { norm } from './project.js'

/** `[id]` → `:id`, `[...path]` → `*path`. */
const segment = (s) => s.replace(/^\[\.\.\.(\w+)\]$/, '*$1').replace(/^\[(\w+)\]$/, ':$1')
const url = (segs) => '/' + segs.map(segment).join('/')
const split = (dir) => dir.split('/').filter(Boolean)

/** Static segments before parameters, parameters before the rest: the most specific pattern matches first. */
function compare(a, b) {
  const rank = (p) => split(p).map((s) => (s[0] === '*' ? 2 : s[0] === ':' ? 1 : 0))
  const [x, y] = [rank(a), rank(b)]
  for (let i = 0; i < Math.min(x.length, y.length); i++) if (x[i] !== y[i]) return x[i] - y[i]
  return x.length - y.length
}

/**
 * The pages of `root`/src/pages, as `{ path, page, layouts }` with files relative to that folder.
 * `routes` go from the most specific pattern down; `errors`, one per `_error.winds`, from the deepest folder up.
 */
export function findPages(root) {
  let files = []
  try {
    files = readdirSync(path.join(root, 'src/pages'), { recursive: true }).map(norm).filter((f) => f.endsWith('.winds'))
  } catch {}
  const layouts = new Map()
  const errorPages = new Map()
  const pages = []
  for (const f of files.sort()) {
    const dir = path.posix.dirname(f) === '.' ? '' : path.posix.dirname(f)
    const name = path.posix.basename(f, '.winds')
    if (name === '_layout') layouts.set(dir, f)
    else if (name === '_error') errorPages.set(dir, f)
    else if (!name.startsWith('_')) pages.push([dir, name, f])
  }
  // The layouts of a folder and of every folder above it, outermost first.
  const wrap = (dir) => ['', ...split(dir).map((_, i, a) => a.slice(0, i + 1).join('/'))].flatMap((d) => layouts.get(d) ?? [])
  // Keyed without parameter names: `[id]` and `[slug]` in one folder match the same URLs.
  const routes = new Map()
  for (const [dir, name, f] of pages) {
    const p = url([...split(dir), ...(name === 'index' ? [] : [name])])
    const key = p.replace(/([:*])\w+/g, '$1')
    if (routes.has(key)) console.warn(`[winds] Two pages for ${p}: src/pages/${routes.get(key).page} and src/pages/${f}`)
    else routes.set(key, { path: p, page: f, layouts: wrap(dir) })
  }
  const errors = [...errorPages]
    .map(([dir, f]) => ({ path: url(split(dir)), page: f, layouts: wrap(dir) }))
    .sort((a, b) => split(b.path).length - split(a.path).length)
  return { routes: [...routes.values()].sort((a, b) => compare(a.path, b.path)), errors }
}

/** The module that starts the router: one lazy import per file, so each page loads when it is first shown. */
export function entry(root) {
  const { routes, errors } = findPages(root)
  const ids = new Map()
  const id = (file) => ids.get(file) ?? (ids.set(file, `p${ids.size}`), ids.get(file))
  const row = (r) => `{ path: ${JSON.stringify(r.path)}, page: ${id(r.page)}, layouts: [${r.layouts.map(id).join(', ')}] }`
  const table = `{\n  routes: [${routes.map(row).join(', ')}],\n  errors: [${errors.map(row).join(', ')}],\n}`
  const css = existsSync(path.join(root, 'src/app.css')) ? `import '/src/app.css'\n` : ''
  const loaders = [...ids].map(([file, v]) => `const ${v} = () => import(${JSON.stringify(`/src/pages/${file}`)})\n`)
  const app = `document.getElementById('app') ?? document.body`
  return `import { start } from 'windsjs/router'\n${css}${loaders.join('')}start(${table}, ${app})\n`
}
