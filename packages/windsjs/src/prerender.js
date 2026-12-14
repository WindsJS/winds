// `winds build --static`: renders each page the site links to, from / and every page without params, into
// the browser build as HTML files, so any static host can serve the site.
import { mkdirSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { pathToFileURL } from 'node:url'

const decode = (p) => {
  try {
    return decodeURIComponent(p)
  } catch {
    return p
  }
}

/** Writes the pages of the build in `out` into `out/client`, and 404.html. Returns the paths written. */
export async function prerender(out) {
  const app = await import(pathToFileURL(path.join(out, 'server/index.js')).href)
  const client = path.join(out, 'client')
  const base = 'http://localhost'
  const write = (file, html) => {
    mkdirSync(path.dirname(file), { recursive: true })
    writeFileSync(file, html)
  }
  const queue = [...new Set(['/', ...app.paths])]
  const seen = new Set(queue)
  const done = []
  for (const p of queue) {
    // A link such as /..%2F..%2Fx must not reach a file outside the build.
    const file = path.join(client, decode(p), 'index.html')
    if (!file.startsWith(client + path.sep)) {
      console.warn(`${p}: outside the build, not written`)
      continue
    }
    const r = await app.default.fetch(new Request(base + p))
    const html = await r.text()
    if (r.status !== 200) {
      console.warn(`${p}: status ${r.status}, not written`)
      continue
    }
    write(file, html)
    done.push(p)
    for (const [, href] of html.matchAll(/\shref="(\/[^"?#]*)/g)) {
      const to = new URL(href, base).pathname
      if (seen.has(to) || path.extname(to)) continue
      seen.add(to)
      queue.push(to)
    }
  }
  // Static hosts serve 404.html for a URL with no file; the browser then shows the page for the URL it is at.
  write(path.join(client, '404.html'), await (await app.default.fetch(new Request(`${base}/404.html`))).text())
  return done
}
