import { expect, test } from 'bun:test'
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { format } from '../src/native.js'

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
    writeFileSync(path.join(dir, 'src/App.winds'), 'derived total = 1\nfunction f() {\n  total = 2\n}\n\n<p>{total}</p>\n')

    const json = winds(['check', '--json'], dir)
    expect(JSON.parse(json.out)).toEqual([
      {
        file: 'src/App.winds',
        line: 3,
        column: 3,
        code: 'W0304',
        message: '`total` is derived and cannot be assigned',
        help: 'Assign to the state it is derived from, or declare it with `state`.',
      },
    ])
    expect(json.code).toBe(1)

    const text = winds(['check', 'src'], dir).out
    expect(text).toContain('src/App.winds:3:3 W0304 `total` is derived and cannot be assigned\n  help: Assign')
    expect(text).toContain('1 problem in 1 file.')
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test('winds check reports type errors at their place in the .winds file', () => {
  const dir = mkdtempSync(path.join(tmpdir(), 'winds-types-'))
  try {
    writeFileSync(path.join(dir, 'package.json'), '{}')
    mkdirSync(path.join(dir, 'src/components'), { recursive: true })
    writeFileSync(path.join(dir, 'src/components/Card.winds'), 'prop title: string\n\n<h2>{title}</h2>\n')
    writeFileSync(path.join(dir, 'src/App.winds'), 'state count = 0\n\n<p>{count.foo}</p>\n<button onclick={(e) => e.key}>+</button>\n<Card title={count} />\n')

    const r = winds(['check', '--json'], dir)
    type Problem = { file: string; line: number; column: number; code: string; message: string }
    const found = JSON.parse(r.out).map((p: Problem) => `${p.file}:${p.line}:${p.column} ${p.code} ${p.message.slice(-8)}`)
    expect(found).toEqual(['src/App.winds:3:11 W0003 (TS2339)', 'src/App.winds:4:27 W0003 (TS2339)', 'src/App.winds:5:7 W0003 (TS2322)'])
    expect(r.code).toBe(1)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test('winds check --fix rewrites habits from other frameworks into Winds', () => {
  const dir = mkdtempSync(path.join(tmpdir(), 'winds-fix-'))
  try {
    writeFileSync(path.join(dir, 'package.json'), '{}')
    const app = path.join(dir, 'App.winds')
    const react = "import { useState } from 'react'\nconst [n, setN] = useState(0)\n\n<button className=\"btn\" onClick={() => setN(n + 1)}>{n}</button>\n"
    writeFileSync(app, react)

    const before = winds(['check', '--json'], dir)
    expect(JSON.parse(before.out)).toContainEqual(expect.objectContaining({ code: 'W0402', fixable: true }))
    expect(before.code).toBe(1)
    expect(winds(['check'], dir).out).toContain('fixable: run `winds check --fix`.')

    const fixed = winds(['check', '--fix'], dir)
    expect(fixed.out).toContain('Fixed App.winds\nNo problems in 1 file.')
    expect(fixed.code).toBe(0)
    expect(readFileSync(app, 'utf8')).toBe('state n = 0\n\n<button class="btn" onclick={() => n = n + 1}>{n}</button>\n')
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

test('winds help, --version and an unknown command', () => {
  expect(winds(['help']).out).toContain('make store <name>')
  expect(winds(['check', '--help']).out).toStartWith('Usage: winds <command>')
  expect(winds(['-v']).out.trim()).toMatch(/^\d+\.\d+\.\d+$/)
  expect(winds(['nope']).code).toBe(1)
})

test('winds new writes a project that passes winds check, and winds make adds components and stores to it', () => {
  const dir = mkdtempSync(path.join(tmpdir(), 'winds-new-'))
  try {
    expect(winds(['new', 'my app'], dir).code).toBe(0)
    const app = path.join(dir, 'my app')
    expect(JSON.parse(readFileSync(path.join(app, 'package.json'), 'utf8'))).toMatchObject({ name: 'my-app', scripts: { dev: 'winds dev' } })
    expect(readFileSync(path.join(app, 'AGENTS.md'), 'utf8')).toContain('# Winds')
    expect(winds(['new', 'my app'], dir).code).toBe(2)

    expect(winds(['make', 'component', 'Card'], path.join(app, 'src')).out).toBe('Created components/Card.winds\n')
    expect(winds(['make', 'component', 'Card'], app).code).toBe(2)
    expect(winds(['make', 'component', 'card'], app).code).toBe(2)
    expect(winds(['make', 'store', 'cart'], app).out).toBe('Created src/stores/cart.winds\n')
    expect(winds(['make', 'store', 'Cart'], app).code).toBe(2)
    expect(winds(['make', 'store', 'cart'], app).code).toBe(2)
    expect(winds(['make', 'page', 'users/[id]'], app).out).toBe('Created src/pages/users/[id].winds\n')
    expect(winds(['make', 'page', '/docs/[...path]'], app).out).toBe('Created src/pages/docs/[...path].winds\n')
    expect(winds(['make', 'page', 'users/_layout'], app).out).toBe('Created src/pages/users/_layout.winds\n')
    expect(winds(['make', 'page', 'users/_error'], app).out).toBe('Created src/pages/users/_error.winds\n')
    expect(winds(['make', 'page', 'contact-us'], app).out).toBe('Created src/pages/contact-us.winds\n')
    expect(readFileSync(path.join(app, 'src/pages/users/[id].winds'), 'utf8')).toBe('prop id: string\n\n<head>\n  <title>Users</title>\n</head>\n\n<h1>Users</h1>\n<p>{id}</p>\n')
    expect(winds(['make', 'page', 'about'], app).code).toBe(2)
    expect(winds(['make', 'page', 'Home'], app).code).toBe(2)
    expect(winds(['make', 'page', 'docs/[...path]/more'], app).code).toBe(2)
    expect(winds(['make', 'widget', 'Home'], app).code).toBe(1)

    const check = winds(['check', '--json'], app)
    expect(JSON.parse(check.out)).toEqual([])
    expect(check.code).toBe(0)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test('winds mcp answers MCP requests over stdio', async () => {
  const dir = mkdtempSync(path.join(tmpdir(), 'winds-mcp-'))
  try {
    writeFileSync(path.join(dir, 'package.json'), '{}')
    writeFileSync(path.join(dir, 'App.winds'), '<p class="a" className="b">hi</p>\n')
    const requests = [
      { id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'test', version: '1' } } },
      { method: 'notifications/initialized' },
      { id: 2, method: 'tools/list' },
      { id: 3, method: 'tools/call', params: { name: 'check', arguments: {} } },
      { id: 4, method: 'tools/call', params: { name: 'fmt', arguments: { paths: ['..'] } } },
      { id: 5, method: 'tools/call', params: { name: 'docs' } },
      { id: 6, method: 'nope' },
    ]
    const p = Bun.spawn([process.execPath, cli, 'mcp'], { cwd: dir, stdin: 'pipe', stdout: 'pipe' })
    p.stdin.write(requests.map((r) => JSON.stringify({ jsonrpc: '2.0', ...r }) + '\n').join(''))
    p.stdin.end()
    const replies = (await new Response(p.stdout).text()).trim().split('\n').map((l) => JSON.parse(l))
    const by = Object.fromEntries(replies.map((r) => [r.id, r]))

    expect(replies).toHaveLength(6)
    expect(by[1].result).toMatchObject({ protocolVersion: '2025-06-18', capabilities: { tools: {} }, serverInfo: { name: 'winds' } })
    expect(by[2].result.tools.map((t: any) => t.name)).toEqual(['docs', 'check', 'fmt', 'explain', 'make'])
    expect(JSON.parse(by[3].result.content[0].text).problems).toContainEqual(expect.objectContaining({ file: 'App.winds', fixable: true }))
    expect(by[4].result).toMatchObject({ isError: true, content: [{ text: '.. is outside the project.' }] })
    expect(by[5].result.content[0].text).toStartWith('# Winds')
    expect(by[6].error.code).toBe(-32601)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test('winds lsp reports problems as a file changes, formats it and fixes it', async () => {
  const dir = mkdtempSync(path.join(tmpdir(), 'winds-lsp-'))
  writeFileSync(path.join(dir, 'package.json'), '{}')
  const p = Bun.spawn([process.execPath, cli, 'lsp'], { cwd: dir, stdin: 'pipe', stdout: 'pipe' })
  try {
    const uri = pathToFileURL(path.join(dir, 'App.winds')).href
    const reader = p.stdout.getReader()
    let buf = Buffer.alloc(0)
    const read = async (): Promise<any> => {
      for (;;) {
        const head = buf.indexOf('\r\n\r\n')
        const length = head < 0 ? 0 : Number(/Content-Length: (\d+)/.exec(buf.subarray(0, head).toString())![1])
        if (head >= 0 && buf.length >= head + 4 + length) {
          const msg = JSON.parse(buf.subarray(head + 4, head + 4 + length).toString())
          buf = buf.subarray(head + 4 + length)
          return msg
        }
        const { value, done } = await reader.read()
        if (done) throw new Error('winds lsp closed its output')
        buf = Buffer.concat([buf, value])
      }
    }
    const send = (msg: object) => {
      const body = Buffer.from(JSON.stringify({ jsonrpc: '2.0', ...msg }))
      p.stdin.write(`Content-Length: ${body.length}\r\n\r\n`)
      p.stdin.write(body)
      p.stdin.flush()
    }

    send({ id: 1, method: 'initialize', params: { capabilities: {} } })
    expect((await read()).result.capabilities).toMatchObject({ documentFormattingProvider: true })
    send({ method: 'initialized', params: {} })

    // The emoji takes two UTF-16 units and four bytes: columns count UTF-16 units, as LSP does.
    const text = '<p title="👋" className="a">hi</p>\n'
    send({ method: 'textDocument/didOpen', params: { textDocument: { uri, languageId: 'winds', version: 1, text } } })
    const opened = await read()
    expect(opened.method).toBe('textDocument/publishDiagnostics')
    const d = opened.params.diagnostics.find((x: any) => x.code === 'W0402')
    expect(d).toMatchObject({ severity: 2, source: 'winds', range: { start: { line: 0, character: 14 } } })
    expect(d.data.length).toBeGreaterThan(0)

    send({ id: 2, method: 'textDocument/codeAction', params: { textDocument: { uri }, range: d.range, context: { diagnostics: [d] } } })
    const actions = (await read()).result
    expect(actions[0]).toMatchObject({ kind: 'quickfix', isPreferred: true, edit: { changes: { [uri]: d.data } } })
    const all = actions.find((a: any) => a.kind === 'source.fixAll.winds')
    expect(all.edit.changes[uri][0].newText).toBe('<p title="👋" class="a">hi</p>\n')

    const messy = '<p   class="a">hi</p>\n'
    send({ method: 'textDocument/didChange', params: { textDocument: { uri, version: 2 }, contentChanges: [{ text: messy }] } })
    expect((await read()).params.diagnostics).toEqual([expect.objectContaining({ code: 'W0401', severity: 4 })])
    send({ id: 3, method: 'textDocument/formatting', params: { textDocument: { uri }, options: { tabSize: 2, insertSpaces: true } } })
    expect((await read()).result).toEqual([
      { range: { start: { line: 0, character: 0 }, end: { line: 1, character: 0 } }, newText: format(messy).code },
    ])

    send({ id: 4, method: 'nope' })
    expect((await read()).error.code).toBe(-32601)
    send({ id: 5, method: 'shutdown' })
    expect((await read()).result).toBeNull()
    send({ method: 'exit' })
    expect(await p.exited).toBe(0)
  } finally {
    p.kill()
    rmSync(dir, { recursive: true, force: true })
  }
})
