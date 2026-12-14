#!/usr/bin/env node
// winds dev | build | preview run Vite with the Winds plugin; a vite.config file is optional.
// winds check [--fix] | fmt | explain use the compiler alone. --json prints machine-readable output.
import { existsSync } from 'node:fs'

const [cmd = 'dev', ...rest] = process.argv.slice(2)
const json = rest.includes('--json')
const args = rest.filter((a) => !a.startsWith('--'))

if (cmd === 'dev' || cmd === 'build' || cmd === 'preview') {
  const { build, createServer, preview } = await import('vite')
  const { default: winds } = await import('./vite.js')
  const own = ['js', 'mjs', 'cjs', 'ts', 'mts', 'cts'].some((ext) => existsSync(`vite.config.${ext}`))
  const config = own ? {} : { configFile: false, plugins: [winds()] }
  if (cmd === 'dev') {
    const server = await createServer(config)
    await server.listen()
    server.printUrls()
    server.bindCLIShortcuts({ print: true })
  } else if (cmd === 'build') {
    await build(config)
  } else {
    ;(await preview(config)).printUrls()
  }
} else if (cmd === 'check') {
  const { check, report } = await import('./check.js')
  try {
    const result = check(args.length ? args : ['.'], { fix: rest.includes('--fix') })
    console.log(json ? JSON.stringify(result.problems, null, 2) : report(result))
    process.exitCode = result.problems.length ? 1 : 0
  } catch (e) {
    console.error(e.message)
    process.exitCode = 2
  }
} else if (cmd === 'fmt') {
  const { fmt, report } = await import('./fmt.js')
  const verify = rest.includes('--check')
  try {
    const result = fmt(args.length ? args : ['.'], { write: !verify })
    console.log(json ? JSON.stringify({ changed: result.changed, problems: result.problems }, null, 2) : report(result, verify))
    process.exitCode = result.problems.length || (verify && result.changed.length) ? 1 : 0
  } catch (e) {
    console.error(e.message)
    process.exitCode = 2
  }
} else if (cmd === 'explain') {
  const { explain } = await import('./native.js')
  const code = (args[0] ?? '').toUpperCase()
  const doc = explain(code)
  if (json) console.log(JSON.stringify(doc ? { code, doc } : null))
  else if (doc) console.log(doc)
  else console.error(code ? `Unknown code ${code}.` : 'Usage: winds explain <code>, for example winds explain W0304')
  process.exitCode = doc ? 0 : 1
} else {
  console.error(`Unknown command "${cmd}". Use: winds dev | build | preview | check [paths] [--fix] | fmt [paths] [--check] | explain <code>`)
  process.exitCode = 1
}
