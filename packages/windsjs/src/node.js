// Serves an app built by `winds build` with node:http, which Bun also runs: files from the client
// build first, then the app's fetch handler for the pages.
import { createReadStream, statSync } from 'node:fs'
import { createServer } from 'node:http'
import path from 'node:path'

const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript',
  '.css': 'text/css',
  '.json': 'application/json',
  '.map': 'application/json',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.gif': 'image/gif',
  '.webp': 'image/webp',
  '.avif': 'image/avif',
  '.ico': 'image/x-icon',
  '.txt': 'text/plain; charset=utf-8',
  '.woff': 'font/woff',
  '.woff2': 'font/woff2',
  '.wasm': 'application/wasm',
  '.webmanifest': 'application/manifest+json',
}

/**
 * Listens for requests to `app`, an object with a `fetch(request)` method such as `dist/server/index.js`
 * exports. Resolves to the server once it listens; port 0 takes any free port.
 * @param {{ fetch: (request: Request) => Response | Promise<Response> }} app
 * @param {{ dir?: string, port?: number, host?: string }} [options]
 * @returns {Promise<import('node:http').Server>}
 */
export function serve(app, { dir = 'dist/client', port = 3000, host } = {}) {
  const root = path.resolve(dir)
  const server = createServer(async (req, res) => {
    try {
      const url = new URL(req.url ?? '/', `http://${req.headers.host ?? 'localhost'}`)
      const file = path.join(root, decodeURIComponent(url.pathname))
      // index.html is the page shell, which the handler fills in.
      if (file.startsWith(root + path.sep) && url.pathname !== '/index.html' && statSync(file, { throwIfNoEntry: false })?.isFile()) {
        res.writeHead(200, { 'content-type': TYPES[path.extname(file)] ?? 'application/octet-stream' })
        return void createReadStream(file).pipe(res)
      }
      // shortcut: no request body, as the handler only renders pages; stream it in when it handles forms.
      const response = await app.fetch(new Request(url, { method: req.method, headers: /** @type {any} */ (req.headers) }))
      res.writeHead(response.status, Object.fromEntries(response.headers))
      res.end(Buffer.from(await response.arrayBuffer()))
    } catch (e) {
      console.error(e)
      res.writeHead(500).end()
    }
  })
  return new Promise((resolve, reject) => server.once('error', reject).listen(port, host, () => resolve(server)))
}
