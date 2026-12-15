// Vite plugin: compiles .winds files, serves their scoped CSS, auto-imports src/components/** and
// src/stores/**, routes src/pages/** and renders them on the server, and hot-updates components in place.
import { existsSync, readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import path from 'node:path'
import { pathToFileURL } from 'node:url'
import { compile } from './native.js'
import { findImports, norm } from './project.js'
import { entry, server as serverModule } from './routes.js'

const STYLE = '?winds&type=style&lang.css'
const ENTRY = '/@winds/entry.js'
/** The module that renders pages on the server. */
const SERVER = '/@winds/server.js'
/** The page a project with src/pages and no index.html is served in. */
const SHELL = `<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  </head>
  <body>
    <div id="app"></div>
    <script type="module" src="${ENTRY}"></script>
  </body>
</html>
`

/** Where the project in `root` has module `name`, or null when it is not installed. */
function find(root, name) {
  try {
    return createRequire(path.join(root, 'package.json')).resolve(name)
  } catch {
    return null
  }
}

/** The Vite plugin that package `name` makes with `make`, when the project in `root` has it installed; null otherwise. */
function plugin(root, name, make = (m) => m.default()) {
  const file = find(root, name)
  return file && import(pathToFileURL(file).href).then(make)
}

/** Tailwind's Vite plugin when the project in `root` has it installed, as winds new sets up; null otherwise. */
export const tailwind = (root) => plugin(root, '@tailwindcss/vite')

/** The Vite plugins of the frameworks whose components .winds files can import, for those the project installed. */
export const frameworks = (root) => [
  // React's plugin is kept to React's files: it would otherwise add Fast Refresh code to plain .ts modules.
  plugin(root, '@vitejs/plugin-react', (m) => m.default({ include: /\.[jt]sx$/ })),
  plugin(root, '@vitejs/plugin-vue'),
  plugin(root, '@sveltejs/vite-plugin-svelte', (m) => m.svelte()),
  plugin(root, '@ripple-ts/vite-plugin', (m) => m.ripple()),
]

export default function winds() {
  let root = process.cwd()
  /** Component or store name → import path. */
  let imports = {}
  /** File → scoped CSS of its last compile. */
  const styles = new Map()
  /** File → JS of its last compile, to tell a style-only edit apart. */
  const scripts = new Map()
  let hmr = false
  let build = false
  let html = ''
  /** The built page shell that the server renders pages into. */
  let template = ''

  const scan = () => {
    imports = findImports(root)
  }
  /** The generated page stands in for index.html. */
  const pages = () => existsSync(path.join(root, 'src/pages'))
  const shell = () => !existsSync(html) && pages()

  const run = (code, file, hot = false, ssr = false) => compile(code, norm(path.relative(root, file)), imports, hot, ssr)

  return {
    name: 'winds',
    enforce: 'pre',
    config: (config, env) => {
      const dir = path.resolve(config.root ?? '')
      const out = config.build?.outDir ?? 'dist'
      template = path.resolve(dir, out, 'client/index.html')
      // A site with pages builds twice: the browser's files, then the server that renders pages into their index.html.
      const ssr = env.command === 'build' &&
        existsSync(path.join(dir, 'src/pages')) && {
          builder: {},
          environments: {
            // shortcut: one CSS file, linked from the page, so rendered pages are styled at once; split it per page when sites grow.
            client: { build: { outDir: path.join(out, 'client'), cssCodeSplit: false } },
            ssr: { build: { outDir: path.join(out, 'server'), rolldownOptions: { input: { index: SERVER } } } },
          },
        }
      return {
        resolve: {
          alias: [{ find: /^~\//, replacement: path.join(dir, 'src') + '/' }],
          // The adapters import each framework from the project, as its components do, even when windsjs is linked.
          dedupe: ['react', 'react-dom', 'vue', 'svelte', 'ripple'],
        },
        // Every browser with ES modules and `<link rel=modulepreload>` that Vite targets needs no polyfill for it.
        build: { modulePreload: { polyfill: false } },
        // Runtime imports appear only in compiled .winds output, which the dependency scanner does not read.
        // The adapters stay apart, so each uses the one copy of its framework that the framework's own files use.
        optimizeDeps: {
          // What the React and Vue adapters import, found only once a page uses them, which would reload the page.
          include: ['windsjs', 'windsjs/internal', 'windsjs/router', ...['react-dom/client', 'vue'].filter((d) => find(dir, d))],
          exclude: ['windsjs/react', 'windsjs/vue', 'windsjs/svelte', 'windsjs/ripple'],
        },
        // The runtime is TypeScript, which Node does not load from node_modules: the server build bundles it.
        ssr: { noExternal: ['windsjs', 'alien-signals'] },
        ...ssr,
      }
    },
    configResolved(config) {
      root = config.root
      html = path.resolve(root, 'index.html')
      hmr = config.command === 'serve' && config.server.hmr !== false
      build = config.command === 'build'
      scan()
    },
    configureServer(server) {
      const dirs = ['/src/components/', '/src/stores/', '/src/pages/'].map((d) => norm(root) + d)
      const css = norm(root) + '/src/app.css'
      // A new or deleted file changes the auto-imports or the routes, which every module may depend on.
      const changed = (file) => {
        const f = norm(file)
        if (f !== css && !(f.endsWith('.winds') && dirs.some((d) => f.startsWith(d)))) return
        scan()
        server.moduleGraph.invalidateAll()
        server.ws.send({ type: 'full-reload' })
      }
      server.watcher.on('add', changed).on('unlink', changed)
      // Pages render on the server, as in production. A request for a file goes on to Vite.
      server.middlewares.use(async (req, res, next) => {
        const url = req.originalUrl ?? req.url ?? '/'
        const page = req.method === 'GET' && req.headers.accept?.includes('text/html') && !/\.\w+$/.test(url.split('?')[0])
        if (!page || !pages()) return next()
        try {
          const index = await server.transformIndexHtml(url, existsSync(html) ? readFileSync(html, 'utf8') : SHELL)
          const { render } = await server.ssrLoadModule(SERVER)
          const r = await render(new Request(new URL(url, `http://${req.headers.host ?? 'localhost'}`)), index)
          res.writeHead(r.status, Object.fromEntries(r.headers))
          res.end(await r.text())
        } catch (e) {
          server.ssrFixStacktrace(e)
          next(e)
        }
      })
      // After Vite's own middleware, which serves index.html when there is one.
      return () =>
        server.middlewares.use(async (req, res, next) => {
          if (!req.url?.split('?')[0].endsWith('.html') || !shell()) return next()
          res.setHeader('Content-Type', 'text/html')
          res.end(await server.transformIndexHtml(req.originalUrl ?? req.url, SHELL))
        })
    },
    resolveId(id) {
      if (id === ENTRY || id === SERVER) return '\0' + id
      if (id.endsWith('index.html') && path.resolve(id) === html && shell()) return html
    },
    load(id) {
      if (id === '\0' + ENTRY) return entry(root)
      // The browser's files are built first, so the server build finds their index.html.
      if (id === '\0' + SERVER) return serverModule(root, build ? readFileSync(template, 'utf8') : undefined)
      if (id === html && shell()) return SHELL
      if (!id.endsWith(STYLE)) return
      const file = id.slice(0, -STYLE.length)
      if (!styles.has(file)) styles.set(file, run(readFileSync(file, 'utf8'), file).css ?? '')
      return styles.get(file)
    },
    transform(code, id, options) {
      if (!id.endsWith('.winds')) return
      const hot = hmr && !options?.ssr
      const out = run(code, id, hot, !!options?.ssr)
      if (out.diagnostics.length) {
        const [d] = out.diagnostics
        const lines = out.diagnostics.map((d) => `${d.code} ${d.message} (${id}:${d.line}:${d.column + 1})${d.help ? `\n  help: ${d.help}` : ''}`)
        this.error({ message: lines.join('\n'), id, loc: { file: id, line: d.line, column: d.column } })
      }
      styles.set(id, out.css ?? '')
      if (hot) scripts.set(id, out.js)
      const css = out.css ? `\nimport ${JSON.stringify(id + STYLE)};` : ''
      // An absolute path, which Vite makes relative to the module for the browser.
      const map = out.map && { ...JSON.parse(out.map), sources: [id] }
      return { code: out.js + css, map, moduleType: 'js' }
    },
    // A style-only edit swaps the CSS and leaves the component alone; any other edit re-renders it in place.
    async hotUpdate({ type, file, modules, read }) {
      if (type !== 'update' || this.environment.name !== 'client' || !scripts.has(file)) return
      const out = run(await read(), file, true)
      if (out.diagnostics.length || out.js !== scripts.get(file)) return
      styles.set(file, out.css ?? '')
      return modules.filter((m) => m.id?.endsWith(STYLE))
    },
  }
}
