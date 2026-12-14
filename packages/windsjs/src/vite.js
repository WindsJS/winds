// Vite plugin: compiles .winds files, serves their scoped CSS and auto-imports src/components/**.
import { readdirSync, readFileSync } from 'node:fs'
import path from 'node:path'
import { compile } from './native.js'

const STYLE = '?winds&type=style&lang.css'
const norm = (p) => p.replaceAll('\\', '/')

/** @returns {import('vite').Plugin} */
export default function winds() {
  let root = process.cwd()
  /** Component name → import path. */
  let components = {}
  /** File → scoped CSS of its last compile. */
  const styles = new Map()

  const scan = () => {
    components = {}
    const dir = path.join(root, 'src/components')
    let files = []
    try {
      files = readdirSync(dir, { recursive: true })
    } catch {}
    for (const f of files) {
      if (!f.endsWith('.winds')) continue
      const name = path.basename(f, '.winds')
      const url = '/src/components/' + norm(f)
      if (components[name]) console.warn(`[winds] Two components named ${name}: ${components[name]} and ${url}`)
      components[name] = url
    }
  }

  const run = (code, file) => compile(code, norm(path.relative(root, file)), components)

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
      scan()
    },
    configureServer(server) {
      const dir = norm(root) + '/src/components/'
      const changed = (file) => {
        if (!file.endsWith('.winds') || !norm(file).startsWith(dir)) return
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
    transform(code, id) {
      if (!id.endsWith('.winds')) return
      const out = run(code, id)
      if (out.diagnostics.length) {
        const [d] = out.diagnostics
        const lines = out.diagnostics.map((d) => `${d.code} ${d.message} (${id}:${d.line}:${d.column + 1})${d.help ? `\n  help: ${d.help}` : ''}`)
        this.error({ message: lines.join('\n'), id, loc: { file: id, line: d.line, column: d.column } })
      }
      styles.set(id, out.css ?? '')
      const css = out.css ? `\nimport ${JSON.stringify(id + STYLE)};` : ''
      // shortcut: no source map yet, add one from oxc codegen when debugging compiled output matters.
      return { code: out.js + css, map: { mappings: '' }, moduleType: 'js' }
    },
  }
}
