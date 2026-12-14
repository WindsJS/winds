// Builds the examples and a new project with the winds CLI, then serves each build with Vite's
// preview server. A spec finds the URL of a build in E2E_<NAME>.
import { execFileSync } from 'node:child_process'
import { mkdirSync, rmSync, symlinkSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { type PreviewServer, preview } from 'vite'

const at = (p: string) => fileURLToPath(new URL(`../${p}`, import.meta.url))
const cli = at('packages/windsjs/src/cli.js')
const out = at('e2e/.out')

/** `winds` run with `args`; its output is in the error when it fails. */
export const winds = (...args: string[]) => execFileSync(process.execPath, [cli, ...args], { encoding: 'utf8' })

/** Lets `dir` import `windsjs` from this checkout, as if it were installed. */
export function link(dir: string) {
  mkdirSync(path.join(dir, 'node_modules'), { recursive: true })
  symlinkSync(at('packages/windsjs'), path.join(dir, 'node_modules/windsjs'), 'junction')
}

export default async function setup() {
  rmSync(out, { recursive: true, force: true })
  const app = path.join(out, 'new-app')
  winds('new', app)
  link(app)

  const servers: PreviewServer[] = []
  for (const [name, root] of Object.entries({
    counter: at('examples/counter'),
    todomvc: at('examples/todomvc'),
    blog: at('examples/blog'),
    new: app,
  })) {
    const outDir = path.join(out, 'dist', name)
    winds('build', root, '--outDir', outDir, '--emptyOutDir')
    const server = await preview({
      root,
      configFile: false,
      logLevel: 'warn',
      build: { outDir },
      preview: { host: '127.0.0.1', port: 0 },
    })
    process.env[`E2E_${name.toUpperCase()}`] = server.resolvedUrls!.local[0]
    servers.push(server)
  }
  return () => Promise.all(servers.map((s) => s.close()))
}
