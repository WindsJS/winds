import { expect, test } from 'bun:test'
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const cli = fileURLToPath(new URL('../src/cli.js', import.meta.url))
const repo = fileURLToPath(new URL('../../..', import.meta.url))
const winds = (args: string[], cwd = repo) => {
  const p = Bun.spawnSync([process.execPath, cli, ...args], { cwd })
  return { code: p.exitCode, out: p.stdout.toString() }
}

test('winds check finds no problems in the examples', () => {
  const r = winds(['check', 'examples', '--json'])
  expect(JSON.parse(r.out)).toEqual([])
  expect(r.code).toBe(0)
})

test('winds check reports each problem with its place and help', () => {
  const dir = mkdtempSync(path.join(tmpdir(), 'winds-check-'))
  try {
    writeFileSync(path.join(dir, 'package.json'), '{}')
    mkdirSync(path.join(dir, 'src'))
    writeFileSync(path.join(dir, 'src/App.winds'), 'derived total = 1\nfunction f() { total = 2 }\n\n<p>{total}</p>\n')

    const json = winds(['check', '--json'], dir)
    expect(JSON.parse(json.out)).toEqual([
      {
        file: 'src/App.winds',
        line: 2,
        column: 16,
        code: 'W0304',
        message: '`total` is derived and cannot be assigned',
        help: 'Assign to the state it is derived from, or declare it with `state`.',
      },
    ])
    expect(json.code).toBe(1)

    const text = winds(['check', 'src'], dir).out
    expect(text).toContain('src/App.winds:2:16 W0304 `total` is derived and cannot be assigned\n  help: Assign')
    expect(text).toContain('1 problem in 1 file.')
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test('winds fmt formats files in place, and --check lists the ones it would change', () => {
  const dir = mkdtempSync(path.join(tmpdir(), 'winds-fmt-'))
  try {
    const app = path.join(dir, 'App.winds')
    const broken = path.join(dir, 'Broken.winds')
    writeFileSync(app, 'state n=0\n<button onclick={n++}>  +1  </button>\n')
    writeFileSync(broken, '<p>{n}\n')

    const check = winds(['fmt', '--check', '--json'], dir)
    expect(JSON.parse(check.out)).toMatchObject({ changed: ['App.winds'], problems: [{ file: 'Broken.winds', code: 'W0201' }] })
    expect(check.code).toBe(1)
    expect(readFileSync(app, 'utf8')).toBe('state n=0\n<button onclick={n++}>  +1  </button>\n')

    expect(winds(['fmt', 'App.winds'], dir).out).toContain('Formatted 1 of 1 file.')
    expect(readFileSync(app, 'utf8')).toBe('state n = 0\n\n<button onclick={n++}>+1</button>\n')
    expect(readFileSync(broken, 'utf8')).toBe('<p>{n}\n')
    expect(winds(['fmt', '--check', 'App.winds'], dir).code).toBe(0)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test('winds fmt --check passes on the examples', () => {
  expect(winds(['fmt', '--check', 'examples']).code).toBe(0)
})

test('winds explain prints the documentation of a code', () => {
  const r = winds(['explain', 'w0304'])
  expect(r.out).toStartWith('## W0304: Assigning a derived value')
  expect(r.code).toBe(0)
  expect(winds(['explain', 'W9999']).code).toBe(1)
})
