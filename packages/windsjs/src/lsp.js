// winds lsp: a language server for editors, over stdio. It reports what winds check reports, except types,
// as the file is edited; formats it; and offers each problem's fix as a quick fix, and all of them as one.
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import * as native from './native.js'
import { findImports, norm, projectRoot } from './project.js'

const FULL_SYNC = 1
const FIX_ALL = 'source.fixAll.winds'

/** Maps byte offsets into `text` to LSP positions: a 0-based line, and a column in UTF-16 units. */
function positions(text) {
  const bytes = Buffer.from(text)
  const starts = [0]
  for (let i = 0; i < bytes.length; i++) if (bytes[i] === 10) starts.push(i + 1)
  return (offset) => {
    let line = 0
    for (let hi = starts.length - 1; line < hi; ) {
      const mid = (line + hi + 1) >> 1
      if (starts[mid] <= offset) line = mid
      else hi = mid - 1
    }
    return { line, character: bytes.subarray(starts[line], offset).toString().length }
  }
}

const rpcError = (code, message) => Object.assign(new Error(message), { rpc: { code, message } })

/** Answers each request on `input` on `output`, framed by Content-Length headers as LSP is. */
export function serve(input = process.stdin, output = process.stdout) {
  const send = (msg) => {
    const body = Buffer.from(JSON.stringify({ jsonrpc: '2.0', ...msg }))
    output.write(`Content-Length: ${body.length}\r\n\r\n`)
    output.write(body)
  }
  const docs = new Map()
  const imports = new Map()

  /** The file's name in its project and the components and stores it can use, as winds check sees them. */
  const project = (uri) => {
    const file = uri.startsWith('file:') ? fileURLToPath(uri) : path.resolve('App.winds')
    const root = projectRoot(path.dirname(file))
    if (!imports.has(root)) imports.set(root, findImports(root))
    return [norm(path.relative(root, file)), imports.get(root)]
  }

  const whole = (text) => ({ start: { line: 0, character: 0 }, end: positions(text)(Buffer.byteLength(text)) })

  const publish = (uri) => {
    const text = docs.get(uri)
    let diagnostics = []
    if (text !== undefined) {
      const at = positions(text)
      const range = (start, end) => ({ start: at(start), end: at(end) })
      diagnostics = native.check(text, ...project(uri)).map((d) => ({
        range: range(d.start, d.end),
        // Unformatted code is a hint while typing; lint rules warn; the rest does not compile.
        severity: d.code === 'W0401' ? 4 : d.code.startsWith('W04') ? 2 : 1,
        code: d.code,
        source: 'winds',
        message: d.help ? `${d.message}\nhelp: ${d.help}` : d.message,
        data: d.fix.map((e) => ({ range: range(e.start, e.end), newText: e.text })),
      }))
    }
    send({ method: 'textDocument/publishDiagnostics', params: { uri, diagnostics } })
  }

  const handle = (method, params, request) => {
    switch (method) {
      case 'initialize':
        return {
          capabilities: {
            textDocumentSync: { openClose: true, change: FULL_SYNC, save: true },
            documentFormattingProvider: true,
            codeActionProvider: { codeActionKinds: ['quickfix', FIX_ALL] },
          },
          serverInfo: { name: 'winds' },
        }
      case 'shutdown':
        return null
      case 'exit':
        return process.exit(0)
      case 'textDocument/didOpen':
      case 'textDocument/didSave':
        // A new or saved file may add a component: look for them again.
        imports.clear()
        if (params.textDocument.text !== undefined) docs.set(params.textDocument.uri, params.textDocument.text)
        return publish(params.textDocument.uri)
      case 'textDocument/didChange':
        docs.set(params.textDocument.uri, params.contentChanges.at(-1).text)
        return publish(params.textDocument.uri)
      case 'textDocument/didClose':
        docs.delete(params.textDocument.uri)
        return publish(params.textDocument.uri)
      case 'textDocument/formatting': {
        const text = docs.get(params.textDocument.uri) ?? ''
        const code = native.format(text).code
        return code == null || code === text ? [] : [{ range: whole(text), newText: code }]
      }
      case 'textDocument/codeAction': {
        const { uri } = params.textDocument
        const edit = (edits) => ({ changes: { [uri]: edits } })
        const actions = params.context.diagnostics
          .filter((d) => d.source === 'winds' && d.data?.length)
          .map((d) => ({
            title: d.code === 'W0401' ? 'Format the file' : `Fix ${d.code}: ${d.message.split('\n')[0]}`,
            kind: 'quickfix',
            diagnostics: [d],
            isPreferred: true,
            edit: edit(d.data),
          }))
        const text = docs.get(uri)
        const only = params.context.only
        if (text !== undefined && (only ? only.some((k) => FIX_ALL.startsWith(k)) : actions.length)) {
          const code = native.fix(text, ...project(uri)).code
          if (code !== text) actions.push({ title: 'Fix all Winds problems', kind: FIX_ALL, edit: edit([{ range: whole(text), newText: code }]) })
        }
        return actions
      }
      default:
        if (request) throw rpcError(-32601, `Unknown method ${method}.`)
    }
  }

  const receive = (msg) => {
    const request = msg.id !== undefined && msg.id !== null
    if (!msg.method) return
    try {
      const result = handle(msg.method, msg.params ?? {}, request)
      if (request) send({ id: msg.id, result: result ?? null })
    } catch (e) {
      if (request) send({ id: msg.id, error: e.rpc ?? { code: -32603, message: e.message } })
      else console.error(`[winds] ${msg.method}: ${e.message}`)
    }
  }

  let buf = Buffer.alloc(0)
  input.on('data', (chunk) => {
    buf = Buffer.concat([buf, chunk])
    for (let head; (head = buf.indexOf('\r\n\r\n')) >= 0; ) {
      const length = Number(/content-length: *(\d+)/i.exec(buf.subarray(0, head).toString())?.[1] ?? 0)
      if (buf.length < head + 4 + length) break
      const body = buf.subarray(head + 4, head + 4 + length).toString()
      buf = buf.subarray(head + 4 + length)
      let msg
      try {
        msg = JSON.parse(body)
      } catch {
        send({ id: null, error: { code: -32700, message: 'Parse error' } })
        continue
      }
      receive(msg)
    }
  })
}
