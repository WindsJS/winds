// winds check: compiles every .winds file and reports its diagnostics.
import { existsSync, readFileSync } from 'node:fs'
import path from 'node:path'
import { compile } from './native.js'
import { describe, files, findComponents, norm, plural, problem } from './project.js'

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
    problems.push(...out.diagnostics.map((d) => problem(file, d)))
  }
  return { files: all.length, problems }
}

/** `check` as text: each problem, then a summary. */
export function report({ files, problems }) {
  const lines = problems.map(describe)
  lines.push(problems.length ? `${plural(problems.length, 'problem')} in ${plural(files, 'file')}.` : `No problems in ${plural(files, 'file')}.`)
  return lines.join('\n')
}
