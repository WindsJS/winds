// winds check: reports the syntax errors, compiler checks, lint findings, formatting and types of
// every .winds file. With --fix it first rewrites what it can, and writes the files it changed.
import { readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import * as native from './native.js'
import { describe, files, findImports, norm, plural, problem, projectRoot } from './project.js'
import { typecheck } from './types.js'

/**
 * The problems in every .winds file under `targets`, after fixing what can be fixed when `fix` is set.
 * Lines and columns are 1-based; columns count UTF-16 units.
 * @returns {{ files: number, fixed: string[], problems: Array<{ file: string, line: number, column: number, code: string, message: string, help?: string, fixable?: true }> }}
 */
export function check(targets, { fix = false } = {}) {
  const imports = new Map()
  const fixed = []
  const problems = []
  const all = targets.flatMap(files)
  for (const file of all) {
    const root = projectRoot(path.dirname(file))
    if (!imports.has(root)) imports.set(root, findImports(root))
    const source = readFileSync(file, 'utf8')
    const name = norm(path.relative(root, file))
    let diagnostics = native.check(source, name, imports.get(root))
    if (fix && diagnostics.some((d) => d.fixable)) {
      const out = native.fix(source, name, imports.get(root))
      if (out.code !== source) {
        writeFileSync(file, out.code)
        fixed.push(norm(path.relative(process.cwd(), file)))
        diagnostics = out.diagnostics
      }
    }
    problems.push(...diagnostics.map((d) => problem(file, d)))
  }
  // Types last, once per project and after the fixes: a file's types depend on the files it uses.
  const within = targets.map((t) => path.resolve(t))
  for (const root of imports.keys()) {
    const found = typecheck(root)
    if (!found) console.warn('[winds] Types not checked: TypeScript is not installed. Run `bun add -d typescript`.')
    for (const p of found ?? []) {
      const wanted = within.some((t) => p.file === t || p.file.startsWith(t + path.sep))
      if (wanted || path.basename(p.file) === 'tsconfig.json') problems.push({ ...p, file: norm(path.relative(process.cwd(), p.file)) })
    }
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
