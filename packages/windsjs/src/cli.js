#!/usr/bin/env node
// The winds CLI. dev, build and preview run Vite with the Winds plugin (a vite.config is optional);
// the other commands use the compiler alone. --json prints machine-readable output.
import { existsSync, readFileSync } from 'node:fs'
import path from 'node:path'
import { pathToFileURL } from 'node:url'
import { parseArgs } from 'node:util'

const HELP = `Usage: winds <command> [options]

Commands:
  dev [root]               Start the dev server; edits update the page in place
  build [root]             Build for production into dist/; a site with src/pages also
                           gets a server that renders them, in dist/server
  preview [root]           Serve the production build
  check [paths]            List syntax, compiler, lint and format problems
  fmt [paths]              Format .winds files in place
  explain <code>           Explain a diagnostic code, such as W0304
  new <folder>             Create a project, styled with Tailwind CSS
  make component <Name>    Add src/components/<Name>.winds
  make store <name>        Add src/stores/<name>.winds
  make page <path>         Add src/pages/<path>.winds, such as users/[id]
  mcp                      Serve the tools to AI agents over MCP (stdio)
  lsp                      Serve problems, formatting and fixes to editors over LSP (stdio)
  help                     Show this help

Options:
  --json                   Machine-readable output, for check, fmt and explain
  --fix                    check: first rewrite what it can and format the files
  --check                  fmt: change nothing; exit with 1 when a file is not formatted
  --port <n>  --host [address]  --open  --strictPort     dev and preview
  --base <path>  --mode <mode>                          dev, build and preview
  --outDir <dir>  --emptyOutDir  --sourcemap            build; preview serves outDir
  --static                 build: also write each page as HTML, for static hosting
  -v, --version            Show the version`

const options = {
  help: { type: 'boolean', short: 'h' },
  version: { type: 'boolean', short: 'v' },
  json: { type: 'boolean' },
  fix: { type: 'boolean' },
  check: { type: 'boolean' },
  port: { type: 'string' },
  host: { type: 'string' },
  open: { type: 'boolean' },
  strictPort: { type: 'boolean' },
  base: { type: 'string' },
  mode: { type: 'string' },
  outDir: { type: 'string' },
  emptyOutDir: { type: 'boolean' },
  sourcemap: { type: 'boolean' },
  static: { type: 'boolean' },
}
// `--host` with no address listens on all of them, as in Vite.
const argv = process.argv.slice(2).map((a, i, all) => (a === '--host' && !/^[^-]/.test(all[i + 1] ?? '') ? '--host=0.0.0.0' : a))
const { values: flags, positionals } = parseArgs({ args: argv, options, strict: false, allowPositionals: true })
const [first = 'dev', ...args] = positionals
const cmd = flags.help ? 'help' : flags.version ? 'version' : first
const json = flags.json === true

/** Leaves out the options that were not given, so Vite keeps its defaults. */
const given = (o) => Object.fromEntries(Object.entries(o).filter(([, v]) => v !== undefined))

const fail = (message, code = 1) => {
  console.error(message)
  process.exitCode = code
}

const commands = {
  help: () => console.log(HELP),
  version: () => console.log(JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8')).version),
  dev: () => vite('dev'),
  build: () => vite('build'),
  preview: () => vite('preview'),
  async check() {
    const { check, report } = await import('./check.js')
    const result = check(args.length ? args : ['.'], { fix: flags.fix === true })
    console.log(json ? JSON.stringify(result.problems, null, 2) : report(result))
    process.exitCode = result.problems.length ? 1 : 0
  },
  async fmt() {
    const { fmt, report } = await import('./fmt.js')
    const verify = flags.check === true
    const result = fmt(args.length ? args : ['.'], { write: !verify })
    console.log(json ? JSON.stringify({ changed: result.changed, problems: result.problems }, null, 2) : report(result, verify))
    process.exitCode = result.problems.length || (verify && result.changed.length) ? 1 : 0
  },
  async explain() {
    const { explain } = await import('./native.js')
    const code = (args[0] ?? '').toUpperCase()
    const doc = explain(code)
    if (json) console.log(JSON.stringify(doc ? { code, doc } : null))
    else if (doc) console.log(doc)
    else console.error(code ? `Unknown code ${code}.` : 'Usage: winds explain <code>, for example winds explain W0304')
    process.exitCode = doc ? 0 : 1
  },
  async new() {
    if (!args[0]) return fail('Usage: winds new <folder>')
    const { project } = await import('./make.js')
    const files = project(args[0])
    const pm = process.env.npm_config_user_agent?.split('/')[0] || 'npm'
    console.log(`Created ${files.length} files in ${args[0]}. Next:\n\n  cd ${args[0]}\n  ${pm} install\n  ${pm} run dev`)
  },
  async make() {
    if (!['component', 'store', 'page'].includes(args[0])) return fail('Usage: winds make component <Name>, winds make store <name>, or winds make page <path>.')
    const { make } = await import('./make.js')
    const { norm, projectRoot } = await import('./project.js')
    console.log(`Created ${norm(path.relative(process.cwd(), make(projectRoot(), args[0], args[1])))}`)
  },
  async mcp() {
    const { serve } = await import('./mcp.js')
    serve()
  },
  async lsp() {
    const { serve } = await import('./lsp.js')
    serve()
  },
}

async function vite(command) {
  const { createBuilder, createServer, preview, resolveConfig } = await import('vite')
  const { default: winds, frameworks, tailwind } = await import('./vite.js')
  const root = path.resolve(args[0] ?? '.')
  const own = ['js', 'mjs', 'cjs', 'ts', 'mts', 'cts'].some((ext) => existsSync(path.join(root, `vite.config.${ext}`)))
  const server = given({ port: flags.port && Number(flags.port), host: flags.host, open: flags.open, strictPort: flags.strictPort })
  const config = {
    root,
    ...given({ base: flags.base, mode: flags.mode }),
    // A project with a vite.config adds Tailwind's plugin itself.
    ...(own ? {} : { configFile: false, plugins: [winds(), tailwind(root), ...frameworks(root)] }),
    build: given({ outDir: flags.outDir, emptyOutDir: flags.emptyOutDir, sourcemap: flags.sourcemap }),
    server,
    preview: server,
  }
  const out = command !== 'dev' && path.resolve(root, (await resolveConfig(config, 'build')).build.outDir)
  const app = out && path.join(out, 'server/index.js')
  if (command === 'build') {
    await (await createBuilder(config, null)).buildApp()
    if (!flags.static) return
    if (!existsSync(app)) return fail('--static needs pages in src/pages.')
    const { prerender } = await import('./prerender.js')
    const done = await prerender(out)
    return console.log(`Wrote ${done.length} pages and 404.html to ${path.relative(process.cwd(), path.join(out, 'client')) || '.'}`)
  }
  // A site with pages runs its server, which renders each page and serves the browser's files.
  if (command === 'preview' && existsSync(app)) {
    const { serve } = await import('./node.js')
    const { default: site } = await import(pathToFileURL(app).href)
    const host = flags.host ?? 'localhost'
    const s = await serve(site, { dir: path.join(out, 'client'), port: flags.port ? Number(flags.port) : 4173, host })
    return console.log(`  Local:   http://${host === '0.0.0.0' ? 'localhost' : host}:${s.address().port}/`)
  }
  const s = command === 'dev' ? await createServer(config) : await preview(config)
  if (command === 'dev') await s.listen()
  s.printUrls()
  s.bindCLIShortcuts({ print: true })
}

if (!Object.hasOwn(commands, cmd)) fail(`Unknown command "${cmd}".\n\n${HELP}`)
else {
  try {
    await commands[cmd]()
  } catch (e) {
    fail(e.message, 2)
  }
}
