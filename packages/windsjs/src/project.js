// Project conventions shared by the Vite plugin and the CLI.
import { existsSync, readdirSync, statSync } from 'node:fs'
import path from 'node:path'

export const norm = (p) => p.replaceAll('\\', '/')

/** The nearest folder at or above `dir` with a package.json, or the current folder. */
export function projectRoot(dir = '.') {
  for (dir = path.resolve(dir); ; dir = path.dirname(dir)) {
    if (existsSync(path.join(dir, 'package.json'))) return dir
    if (path.dirname(dir) === dir) return process.cwd()
  }
}

const SKIP = new Set(['node_modules', 'dist', 'target'])

/** Every .winds file at or under `target`, skipping dependencies, build output and dot folders. */
export function files(target) {
  if (!existsSync(target)) throw new Error(`No such file or folder: ${target}`)
  if (!statSync(target).isDirectory()) return [target]
  return readdirSync(target, { withFileTypes: true })
    .filter((e) => !e.name.startsWith('.') && !SKIP.has(e.name))
    .flatMap((e) => {
      const p = path.join(target, e.name)
      return e.isDirectory() ? files(p) : e.name.endsWith('.winds') ? [p] : []
    })
}

/** A diagnostic from the addon as a problem in `file`, with 1-based lines and columns. */
export function problem(file, d) {
  const at = { file: norm(path.relative(process.cwd(), file)), line: d.line, column: d.column + 1 }
  return { ...at, code: d.code, message: d.message, ...(d.help ? { help: d.help } : {}), ...(d.fixable ? { fixable: true } : {}) }
}

/** A problem as text: `file:line:column code message`, its help below it. */
export const describe = (p) => `${p.file}:${p.line}:${p.column} ${p.code} ${p.message}${p.help ? `\n  help: ${p.help}` : ''}`

export const plural = (count, word) => `${count} ${word}${count === 1 ? '' : 's'}`

/** Name → import path of every .winds file under `root`/src/components and `root`/src/stores: what files use without importing. */
export function findImports(root) {
  const found = {}
  for (const folder of ['components', 'stores']) {
    let files = []
    try {
      files = readdirSync(path.join(root, 'src', folder), { recursive: true })
    } catch {}
    for (const f of files) {
      if (!f.endsWith('.winds')) continue
      const name = path.basename(f, '.winds')
      const url = `/src/${folder}/${norm(f)}`
      if (found[name]) console.warn(`[winds] Two files named ${name}: ${found[name]} and ${url}`)
      found[name] = url
    }
  }
  return found
}
