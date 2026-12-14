// Builds the same counter and TodoMVC in Winds, Svelte, Solid and Vue Vapor, and prints the
// JavaScript each ships, gzipped. CSS is left out: every framework here puts it in a .css file.
// Usage: bun install && node run.js (in bench/size)
import { spawnSync } from 'node:child_process'
import { appendFileSync, readdirSync, readFileSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { gzipSync } from 'node:zlib'
import solid from '@solidjs/vite-plugin'
import { svelte } from '@sveltejs/vite-plugin-svelte'
import vue from '@vitejs/plugin-vue'
import { build } from 'vite'

const here = fileURLToPath(new URL('.', import.meta.url))
const root = path.join(here, '../..')
const version = (pkg) => JSON.parse(readFileSync(path.join(here, 'node_modules', pkg, 'package.json'), 'utf8')).version
const frameworks = {
  [`Svelte ${version('svelte')}`]: ['svelte', () => [svelte()]],
  [`Solid ${version('solid-js')}`]: ['solid', () => [solid()]],
  [`Vue Vapor ${version('vue')}`]: ['vue', () => [vue()]],
}

const gzipped = (dir) => {
  const assets = path.join(dir, 'dist/assets')
  const js = readdirSync(assets).filter((f) => f.endsWith('.js'))
  return js.reduce((sum, f) => sum + gzipSync(readFileSync(path.join(assets, f))).length, 0)
}

const rows = []
for (const app of ['counter', 'todomvc']) {
  const example = path.join(root, 'examples', app)
  const cli = path.join(root, 'packages/windsjs/src/cli.js')
  if (spawnSync(process.execPath, [cli, 'build'], { cwd: example, stdio: ['ignore', 'ignore', 'inherit'] }).status) {
    throw new Error(`winds build failed in examples/${app}`)
  }
  const sizes = [gzipped(example)]
  for (const [dir, plugins] of Object.values(frameworks)) {
    const at = path.join(here, dir, app)
    await build({
      root: at,
      logLevel: 'error',
      plugins: plugins(),
      // The same settings Winds builds with; the Options API is off, as Vue advises when no component uses it.
      build: { modulePreload: { polyfill: false } },
      define: { __VUE_OPTIONS_API__: 'false' },
    })
    sizes.push(gzipped(at))
  }
  rows.push(`| ${app} | ${sizes.map((s) => `${(s / 1000).toFixed(2)} kB`).join(' | ')} |`)
}

const table = [
  `| JS, gzip | Winds | ${Object.keys(frameworks).join(' | ')} |`,
  `|---|${'---:|'.repeat(Object.keys(frameworks).length + 1)}`,
  ...rows,
].join('\n')
console.log(table)
if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${table}\n`)
