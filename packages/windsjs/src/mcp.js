// winds mcp: a Model Context Protocol server over stdio, so an AI agent can read the Winds
// reference, check and format its files, and add components and stores. One JSON-RPC 2.0 message per line.
import { readFileSync } from 'node:fs'
import path from 'node:path'
import { createInterface } from 'node:readline'
import { check } from './check.js'
import { fmt } from './fmt.js'
import { make } from './make.js'
import { docs, explain } from './native.js'
import { norm, projectRoot } from './project.js'

const VERSIONS = ['2025-11-25', '2025-06-18', '2025-03-26', '2024-11-05']
const { version } = JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8'))

const paths = {
  type: 'array',
  items: { type: 'string' },
  description: 'Files or folders inside the project. Default: the whole project.',
}

/** The targets of a call, which stay inside the folder the server runs in. */
function inside(list = ['.']) {
  for (const p of list) {
    const rel = path.relative(process.cwd(), path.resolve(p))
    if (rel.startsWith('..') || path.isAbsolute(rel)) throw new Error(`${p} is outside the project.`)
  }
  return list
}

const tools = {
  docs: {
    description: 'The Winds language reference. Read it before you write or edit a .winds file.',
    inputSchema: { type: 'object', properties: {} },
    run: () => docs(),
  },
  check: {
    description:
      'Every problem in the .winds files: syntax, compiler checks, lint rules, formatting and types, each with a help line that says what to write instead. With fix, it first rewrites what it can and formats the files. Done means it finds no problems.',
    inputSchema: { type: 'object', properties: { paths, fix: { type: 'boolean', description: 'Rewrite what can be fixed.' } } },
    run: (a) => check(inside(a.paths), { fix: a.fix === true }),
  },
  fmt: {
    description: 'Formats the .winds files in place. A file with syntax errors stays as it is, and its errors are listed.',
    inputSchema: { type: 'object', properties: { paths } },
    run: (a) => fmt(inside(a.paths), { write: true }),
  },
  explain: {
    description: 'The documentation of a diagnostic code, such as W0304.',
    inputSchema: { type: 'object', properties: { code: { type: 'string' } }, required: ['code'] },
    run: (a) => explain(String(a.code).toUpperCase()) ?? `Unknown code ${a.code}.`,
  },
  make: {
    description:
      'Adds src/components/<Name>.winds, which any file uses as <Name />; src/stores/<name>.winds, which any file uses as `name`; or src/pages/<path>.winds, the page for that URL. Never replaces a file.',
    inputSchema: {
      type: 'object',
      properties: {
        kind: { type: 'string', enum: ['component', 'store', 'page'] },
        name: { type: 'string', description: 'PascalCase for a component, camelCase for a store, a path such as users/[id] for a page.' },
      },
      required: ['kind', 'name'],
    },
    run: (a) => norm(path.relative(process.cwd(), make(projectRoot(), a.kind, a.name))),
  },
}

const rpcError = (code, message) => Object.assign(new Error(message), { rpc: { code, message } })

function handle(method, params) {
  switch (method) {
    case 'initialize':
      return {
        protocolVersion: VERSIONS.includes(params.protocolVersion) ? params.protocolVersion : VERSIONS[0],
        capabilities: { tools: {} },
        serverInfo: { name: 'winds', version },
        instructions: 'Read the docs tool before writing Winds. After each edit run check with fix; done means check finds no problems.',
      }
    case 'ping':
      return {}
    case 'tools/list':
      return { tools: Object.entries(tools).map(([name, { description, inputSchema }]) => ({ name, description, inputSchema })) }
    case 'tools/call': {
      const tool = Object.hasOwn(tools, params.name) && tools[params.name]
      if (!tool) throw rpcError(-32602, `Unknown tool ${params.name}.`)
      try {
        const out = tool.run(params.arguments ?? {})
        return { content: [{ type: 'text', text: typeof out === 'string' ? out : JSON.stringify(out, null, 2) }] }
      } catch (e) {
        return { content: [{ type: 'text', text: e.message }], isError: true }
      }
    }
    default:
      throw rpcError(-32601, `Unknown method ${method}.`)
  }
}

/** Answers each request on `input` on `output`. Notifications get no answer. */
export function serve(input = process.stdin, output = process.stdout) {
  const send = (msg) => output.write(JSON.stringify({ jsonrpc: '2.0', ...msg }) + '\n')
  createInterface({ input }).on('line', (line) => {
    if (!line.trim()) return
    let msg
    try {
      msg = JSON.parse(line)
    } catch {
      return send({ id: null, error: { code: -32700, message: 'Parse error' } })
    }
    if (msg?.id === undefined || msg.id === null) return
    try {
      send({ id: msg.id, result: handle(msg.method, msg.params ?? {}) })
    } catch (e) {
      send({ id: msg.id, error: e.rpc ?? { code: -32603, message: e.message } })
    }
  })
}
