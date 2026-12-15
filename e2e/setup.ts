// Builds the examples and a new project with the winds CLI, then serves each build: with Vite's preview
// server as a single-page app, the blog also from its own server, under Node and under Bun, and as
// static files, and the interop example also from its own server under Node. A spec finds the URL of each in E2E_<NAME>.
import { execFileSync, spawn } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, rmSync, symlinkSync } from 'node:fs'
import type { AddressInfo } from 'node:net'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { preview } from 'vite'
import { serve } from '../packages/windsjs/src/node.js'

const at = (p: string) => fileURLToPath(new URL(`../${p}`, import.meta.url))
const cli = at('packages/windsjs/src/cli.js')
const out = at('e2e/.out')
const dist = (name: string) => path.join(out, 'dist', name)

/** `winds` run with `args`; its output is in the error when it fails. */
export const winds = (...args: string[]) => execFileSync(process.execPath, [cli, ...args], { encoding: 'utf8' })

/** Lets `dir` import `windsjs`, and the Tailwind packages that winds new adds, from this checkout, as if installed. */
export function link(dir: string) {
  mkdirSync(path.join(dir, 'node_modules/@tailwindcss'), { recursive: true })
  symlinkSync(at('packages/windsjs'), path.join(dir, 'node_modules/windsjs'), 'junction')
  for (const name of ['tailwindcss', '@tailwindcss/vite'])
    symlinkSync(at(`packages/windsjs/node_modules/${name}`), path.join(dir, 'node_modules', name), 'junction')
}

/** The URL `winds preview` prints once it listens. */
function listening(child: ReturnType<typeof spawn>): Promise<string> {
  return new Promise((resolve, reject) => {
    let text = ''
    child.stdout!.on('data', (d) => {
      text += d
      const m = /Local:\s+(\S+)/.exec(text)
      if (m) resolve(m[1])
    })
    child.on('error', reject).on('exit', (code) => reject(new Error(`winds preview exited with ${code}: ${text}`)))
  })
}

export default async function setup() {
  rmSync(out, { recursive: true, force: true })
  const app = path.join(out, 'new-app')
  winds('new', app)
  link(app)

  const closers: Array<() => unknown> = []
  // A site with pages puts the browser's files in client/, which work alone as a single-page app.
  for (const [name, root, files] of [
    ['counter', at('examples/counter'), ''],
    ['todomvc', at('examples/todomvc'), ''],
    ['blog', at('examples/blog'), 'client'],
    ['interop', at('examples/interop'), 'client'],
    ['new', app, 'client'],
  ]) {
    winds('build', root, '--outDir', dist(name), '--emptyOutDir')
    const server = await preview({
      root,
      configFile: false,
      logLevel: 'warn',
      build: { outDir: path.join(dist(name), files) },
      preview: { host: '127.0.0.1', port: 0 },
    })
    process.env[`E2E_${name.toUpperCase()}`] = server.resolvedUrls!.local[0]
    closers.push(() => server.close())
  }

  const { default: blog } = await import(pathToFileURL(path.join(dist('blog'), 'server/index.js')).href)
  const node = await serve(blog, { dir: path.join(dist('blog'), 'client'), port: 0, host: '127.0.0.1' })
  process.env.E2E_BLOG_NODE = `http://127.0.0.1:${(node.address() as AddressInfo).port}/`
  closers.push(() => node.close())

  const { default: interop } = await import(pathToFileURL(path.join(dist('interop'), 'server/index.js')).href)
  const mixed = await serve(interop, { dir: path.join(dist('interop'), 'client'), port: 0, host: '127.0.0.1' })
  process.env.E2E_INTEROP_SSR = `http://127.0.0.1:${(mixed.address() as AddressInfo).port}/`
  closers.push(() => mixed.close())

  const bun = spawn('bun', [cli, 'preview', at('examples/blog'), '--outDir', dist('blog'), '--port', '0', '--host', '127.0.0.1'])
  closers.push(() => bun.kill())
  // Without Bun, its specs are skipped.
  process.env.E2E_BLOG_BUN = await listening(bun).catch(() => '')

  // As a static host serves files: a folder's index.html, else 404.html.
  winds('build', at('examples/blog'), '--outDir', dist('static'), '--emptyOutDir', '--static')
  const site = path.join(dist('static'), 'client')
  const host = await serve(
    {
      fetch(request) {
        const file = path.join(site, decodeURIComponent(new URL(request.url).pathname), 'index.html')
        const found = existsSync(file)
        const body = readFileSync(found ? file : path.join(site, '404.html'))
        return new Response(body, { status: found ? 200 : 404, headers: { 'content-type': 'text/html' } })
      },
    },
    { dir: site, port: 0, host: '127.0.0.1' },
  )
  process.env.E2E_BLOG_STATIC = `http://127.0.0.1:${(host.address() as AddressInfo).port}/`
  closers.push(() => host.close())

  return () => Promise.all(closers.map((close) => close()))
}
