// winds check: reports the syntax errors, compiler checks, lint findings and formatting of every
// .winds file. With --fix it first rewrites what it can, and writes the files it changed.
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import * as native from './native.js'
import { describe, files, findComponents, norm, plural, problem } from './project.js'

/** The nearest folder at or above `file`'s with a package.json; its src/components are auto-imported. */
function projectRoot(file) {
  for (let dir = path.dirname(path.resolve(file)); ; dir = path.dirname(dir)) {
    if (existsSync(path.join(dir, 'package.json'))) return dir
    if (path.dirname(dir) === dir) return process.cwd()
  }
}

/**
 * The problems in every .winds file under `targets`, after fixing what can be fixed when `fix` is set.
 * Lines and columns are 1-based; columns count UTF-16 units.
 * @returns {{ files: number, fixed: string[], problems: Array<{ file: string, line: number, column: number, code: string, message: string, help?: string, fixable?: true }> }}
 */
export function check(targets, { fix = false } = {}) {
  const components = new Map()
  const fixed = []
  const problems = []
  const all = targets.flatMap(files)
  for (const file of all) {
    const root = projectRoot(file)
    if (!components.has(root)) components.set(root, findComponents(root))
    const source = readFileSync(file, 'utf8')
    const name = norm(path.relative(root, file))
    let diagnostics = native.check(source, name, components.get(root))
    if (fix && diagnostics.some((d) => d.fixable)) {
      const out = native.fix(source, name, components.get(root))
      if (out.code !== source) {
        writeFileSync(file, out.code)
        fixed.push(norm(path.relative(process.cwd(), file)))
        diagnostics = out.diagnostics
      }
    }
    problems.push(...diagnostics.map((d) => problem(file, d)))
  }
  return { files: all.length, fixed, problems }
}

/** `check` as text: the files fixed, each problem, then a summary. */
export function report({ files, fixed, problems }) {
  const lines = fixed.map((f) => `Fixed ${f}`)
  lines.push(...problems.map(describe))
  const fixable = problems.filter((p) => p.fixable).length
  if (!problems.length) lines.push(`No problems in ${plural(files, 'file')}.`)
  else if (!fixable) lines.push(`${plural(problems.length, 'problem')} in ${plural(files, 'file')}.`)
  else lines.push(`${plural(problems.length, 'problem')} in ${plural(files, 'file')}, ${fixable} fixable: run \`winds check --fix\`.`)
  return lines.join('\n')
}
