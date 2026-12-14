// winds check: compiles every .winds file and reports its diagnostics.
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs'
import path from 'node:path'
import { compile } from './native.js'
import { findComponents, norm } from './project.js'

const SKIP = new Set(['node_modules', 'dist', 'target'])

/** Every .winds file at or under `target`, skipping dependencies, build output and dot folders. */
function files(target) {
  if (!existsSync(target)) throw new Error(`No such file or folder: ${target}`)
  if (!statSync(target).isDirectory()) return [target]
  return readdirSync(target, { withFileTypes: true })
    .filter((e) => !e.name.startsWith('.') && !SKIP.has(e.name))
    .flatMap((e) => {
      const p = path.join(target, e.name)
      return e.isDirectory() ? files(p) : e.name.endsWith('.winds') ? [p] : []
    })
}

/** The nearest folder at or above `file`'s with a package.json; its src/components are auto-imported. */
function projectRoot(file) {
  for (let dir = path.dirname(path.resolve(file)); ; dir = path.dirname(dir)) {
    if (existsSync(path.join(dir, 'package.json'))) return dir
    if (path.dirname(dir) === dir) return process.cwd()
  }
}

/**
 * The problems in every .winds file under `targets`. Lines and columns are 1-based; columns count UTF-16 units.
 * @returns {{ files: number, problems: Array<{ file: string, line: number, column: number, code: string, message: string, help?: string }> }}
 */
export function check(targets) {
  const components = new Map()
  const problems = []
  const all = targets.flatMap(files)
  for (const file of all) {
    const root = projectRoot(file)
    if (!components.has(root)) components.set(root, findComponents(root))
    const out = compile(readFileSync(file, 'utf8'), norm(path.relative(root, file)), components.get(root))
    for (const d of out.diagnostics) {
      const at = { file: norm(path.relative(process.cwd(), file)), line: d.line, column: d.column + 1 }
      problems.push({ ...at, code: d.code, message: d.message, ...(d.help ? { help: d.help } : {}) })
    }
  }
  return { files: all.length, problems }
}

/** `check` as text: one `file:line:column code message` line per problem, its help below it, then a summary. */
export function format({ files, problems }) {
  const lines = problems.map((p) => `${p.file}:${p.line}:${p.column} ${p.code} ${p.message}${p.help ? `\n  help: ${p.help}` : ''}`)
  const n = (count, word) => `${count} ${word}${count === 1 ? '' : 's'}`
  lines.push(problems.length ? `${n(problems.length, 'problem')} in ${n(files, 'file')}.` : `No problems in ${n(files, 'file')}.`)
  return lines.join('\n')
}
