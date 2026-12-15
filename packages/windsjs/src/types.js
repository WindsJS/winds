// The type pass of winds check: each .winds file under src/ becomes TypeScript in
// node_modules/.winds/types, tsc checks it with the project's own .ts files, and each
// error is mapped back to the place in the file that caused it.
import { spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import * as native from './native.js'
import { files, findImports, norm } from './project.js'

const here = path.dirname(fileURLToPath(import.meta.url))
// A file that does not parse still exports something, so the files that import it are checked.
const BROKEN = { code: 'declare const $$default: any\nexport default $$default\n', segs: [] }

/**
 * The type errors in the project at `root`, in its .winds and .ts files, or null when TypeScript is not
 * installed. `file` is absolute; lines and columns are 1-based, and columns count UTF-16 units.
 * @returns {Array<{ file: string, line: number, column: number, code: string, message: string }> | null}
 */
export function typecheck(root) {
  const src = path.join(root, 'src')
  if (!existsSync(src)) return []
  const tsc = resolve(root, 'typescript/package.json') ?? resolve(here, 'typescript/package.json')
  if (!tsc) return null
  const out = path.join(root, 'node_modules', '.winds', 'types')
  rmSync(out, { recursive: true, force: true })
  // The Vite alias `~/` is a path in the tsconfig, which looks in src/ and then here.
  const imports = Object.fromEntries(Object.entries(findImports(root)).map(([name, url]) => [name, url.replace('/src/', '~/')]))
  const virtual = new Map()
  for (const file of files(src)) {
    const name = norm(path.relative(root, file))
    const source = readFileSync(file, 'utf8')
    const types = native.types(source, name, imports) ?? BROKEN
    const target = path.join(out, `${name}.ts`)
    mkdirSync(path.dirname(target), { recursive: true })
    writeFileSync(target, types.code)
    virtual.set(target, { file, source, ...types })
  }
  const config = path.join(out, 'tsconfig.json')
  mkdirSync(out, { recursive: true })
  writeFileSync(config, JSON.stringify(tsconfig(root, out), null, 2))
  const bin = path.join(path.dirname(tsc), 'bin', 'tsc')
  const r = spawnSync(process.execPath, [bin, '-p', config, '--pretty', 'false'], { cwd: root, encoding: 'utf8' })
  if (r.error) throw r.error
  return errors(r.stdout, root, virtual)
}

/** The file `name` resolves to from `dir`, or undefined. */
function resolve(dir, name) {
  try {
    return createRequire(path.join(dir, 'package.json')).resolve(name)
  } catch {}
}

function tsconfig(root, out) {
  const own = path.join(root, 'tsconfig.json')
  const vite = resolve(root, 'vite/package.json') ?? resolve(here, 'vite/package.json')
  // Vite types `import.meta.env` and asset imports. Its path is passed, as tsc may not find what Bun resolves.
  const client = vite && path.join(path.dirname(vite), 'client.d.ts')
  const [r, o] = [norm(root), norm(out)]
  return {
    ...(existsSync(own) ? { extends: norm(own) } : {}),
    compilerOptions: {
      ...(existsSync(own) ? {} : { strict: true, target: 'ES2022', lib: ['ES2022', 'DOM', 'DOM.Iterable'], jsx: 'react-jsx', skipLibCheck: true, types: [] }),
      module: 'ESNext',
      moduleResolution: 'bundler',
      noEmit: true,
      allowImportingTsExtensions: true,
      rootDirs: [r, o],
      // `windsjs` is the runtime of this compiler, installed or not.
      paths: { '~/*': [`${r}/src/*`, `${o}/src/*`], windsjs: [norm(path.join(here, 'runtime/index.ts'))] },
      // The generated code has names it never reads, and an effect returns only its cleanup.
      noUnusedLocals: false,
      noUnusedParameters: false,
      noImplicitReturns: false,
    },
    include: [`${r}/src`, o],
    files: [path.join(here, 'markup.d.ts'), ...(client && existsSync(client) ? [client] : [])].map(norm),
  }
}

/** tsc's errors in files of the project, the generated ones mapped back to their .winds file. */
function errors(stdout, root, virtual) {
  const found = []
  let last = null
  for (const line of stdout.split(/\r?\n/)) {
    // A message of several lines continues indented.
    if (/^\s/.test(line)) {
      if (last) last.message += `\n${line}`
      continue
    }
    const m = /^(?:(.+)\((\d+),(\d+)\): )?error (TS\d+): (.*)$/.exec(line)
    if (!m) continue
    const [, name, row, col, ts, message] = m
    const file = name ? path.resolve(root, name) : path.join(root, 'tsconfig.json')
    const v = virtual.get(file)
    const foreign = !file.startsWith(root + path.sep) || file.split(path.sep).includes('node_modules')
    last = v ? place(v, +row, +col) : foreign && name ? null : { file, line: +row || 1, column: +col || 1 }
    if (last) found.push(Object.assign(last, { code: 'W0003', message: `${message} (${ts})` }))
  }
  return found
}

/** A line and column of the generated code as a place in the .winds file. */
function place({ file, source, code, segs }, row, col) {
  let i = 0
  for (let l = 1; l < row; l++) i = code.indexOf('\n', i) + 1
  // tsc counts UTF-16 units, the segments count bytes.
  const pos = Buffer.byteLength(code.slice(0, i + col - 1))
  let at = 0
  for (let k = 0; k < segs.length; k += 3) {
    const [a, b, len] = [segs[k], segs[k + 1], segs[k + 2]]
    if (a > pos) {
      // The quote before a quoted prop name.
      if (a === pos + 1) at = b
      break
    }
    // Generated code between two pieces points at the piece before it.
    at = pos < a + len ? b + pos - a : b
  }
  const before = Buffer.from(source).subarray(0, at).toString()
  return { file, line: before.split('\n').length, column: before.length - before.lastIndexOf('\n') }
}
