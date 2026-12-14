// winds fmt: formats every .winds file in place, or with --check lists the files it would change.
import { readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { format } from './native.js'
import { describe, files, norm, plural, problem } from './project.js'

/**
 * Formats every .winds file under `targets`, writing only when `write` is set. A file with
 * errors stays as it is, and its errors are the problems.
 * @returns {{ files: number, changed: string[], problems: Array<{ file: string, line: number, column: number, code: string, message: string, help?: string }> }}
 */
export function fmt(targets, { write }) {
  const changed = []
  const problems = []
  const all = targets.flatMap(files)
  for (const file of all) {
    const source = readFileSync(file, 'utf8')
    const out = format(source)
    if (out.code == null) problems.push(...out.diagnostics.map((d) => problem(file, d)))
    else if (out.code !== source) {
      changed.push(norm(path.relative(process.cwd(), file)))
      if (write) writeFileSync(file, out.code)
    }
  }
  return { files: all.length, changed, problems }
}

/** `fmt` as text: the files formatted, or with `check` the files to format, then problems and a summary. */
export function report({ files, changed, problems }, check) {
  const lines = changed.map((f) => (check ? `Not formatted: ${f}` : `Formatted ${f}`))
  lines.push(...problems.map(describe))
  if (problems.length) lines.push(`${plural(problems.length, 'problem')} kept files as they are.`)
  if (!check) lines.push(`Formatted ${changed.length} of ${plural(files, 'file')}.`)
  else if (changed.length) lines.push(`${plural(changed.length, 'file')} of ${files} not formatted. Run \`winds fmt\` to format them.`)
  else lines.push(`All ${plural(files, 'file')} formatted.`)
  return lines.join('\n')
}
