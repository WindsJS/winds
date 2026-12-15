// Runs `winds lsp` from the windsjs installed in the project, so the editor and `winds check` use the same compiler.
const { existsSync } = require('node:fs')
const path = require('node:path')
const { window, workspace } = require('vscode')
const { LanguageClient, TransportKind } = require('vscode-languageclient/node')

let client

/** The windsjs CLI in the node_modules of `dir` or of a folder above it. */
function findCli(dir) {
  for (;;) {
    const cli = path.join(dir, 'node_modules', 'windsjs', 'src', 'cli.js')
    if (existsSync(cli)) return cli
    const up = path.dirname(dir)
    if (up === dir) return undefined
    dir = up
  }
}

exports.activate = async () => {
  const doc = window.activeTextEditor?.document
  const dirs = (workspace.workspaceFolders ?? []).map((f) => f.uri.fsPath)
  if (doc?.languageId === 'winds' && doc.uri.scheme === 'file') dirs.unshift(path.dirname(doc.uri.fsPath))
  const cli = dirs.map(findCli).find(Boolean)
  if (!cli) {
    window.showWarningMessage('Winds: windsjs is not installed in this project, so .winds files are highlighted but not checked or formatted.')
    return
  }
  client = new LanguageClient(
    'winds',
    'Winds',
    { module: cli, args: ['lsp'], transport: TransportKind.stdio },
    { documentSelector: [{ scheme: 'file', language: 'winds' }] },
  )
  await client.start()
}

exports.deactivate = () => client?.stop()
