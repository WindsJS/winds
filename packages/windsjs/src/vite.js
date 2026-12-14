// Vite plugin: compiles .winds files, serves their scoped CSS, auto-imports src/components/** and
// src/stores/**, and hot-updates components in place on the dev server.
import { readFileSync } from 'node:fs'
import path from 'node:path'
import { compile } from './native.js'
import { findImports, norm } from './project.js'

const STYLE = '?winds&type=style&lang.css'

/** @returns {import('vite').Plugin} */
export default function winds() {
  let root = process.cwd()
  /** Component or store name → import path. */
  let imports = {}
  /** File → scoped CSS of its last compile. */
  const styles = new Map()
  /** File → JS of its last compile, to tell a style-only edit apart. */
  const scripts = new Map()
  let hmr = false

  const scan = () => {
    imports = findImports(root)
  }

  const run = (code, file, hot = false) => compile(code, norm(path.relative(root, file)), imports, hot)

  return {
    name: 'winds',
    enforce: 'pre',
    config: (config) => ({
      resolve: { alias: [{ find: /^~\//, replacement: path.resolve(config.root ?? '', 'src') + '/' }] },
      // Runtime imports appear only in compiled .winds output, which the dependency scanner does not read.
      optimizeDeps: { include: ['windsjs', 'windsjs/internal'] },
    }),
    configResolved(config) {
      root = config.root
      hmr = config.command === 'serve' && config.server.hmr !== false
      scan()
    },
    configureServer(server) {
      const dirs = ['/src/components/', '/src/stores/'].map((d) => norm(root) + d)
      const changed = (file) => {
        if (!file.endsWith('.winds') || !dirs.some((d) => norm(file).startsWith(d))) return
        scan()
        server.moduleGraph.invalidateAll()
        server.ws.send({ type: 'full-reload' })
      }
      server.watcher.on('add', changed).on('unlink', changed)
    },
    load(id) {
      if (!id.endsWith(STYLE)) return
      const file = id.slice(0, -STYLE.length)
      if (!styles.has(file)) styles.set(file, run(readFileSync(file, 'utf8'), file).css ?? '')
      return styles.get(file)
    },
    transform(code, id, options) {
      if (!id.endsWith('.winds')) return
      const hot = hmr && !options?.ssr
      const out = run(code, id, hot)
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
