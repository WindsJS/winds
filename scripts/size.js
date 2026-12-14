// Builds the examples and fails when one's JavaScript, gzipped, outgrows its budget.
// Usage: node scripts/size.js
import { spawnSync } from 'node:child_process'
import { readdirSync, readFileSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { gzipSync } from 'node:zlib'

// Bytes of gzipped JavaScript, counted in kB of 1,000 bytes as Vite reports them.
const budgets = { counter: 3000, todomvc: 7000 }

const root = fileURLToPath(new URL('..', import.meta.url))
const cli = path.join(root, 'packages/windsjs/src/cli.js')
let over = false
for (const [name, budget] of Object.entries(budgets)) {
  const dir = path.join(root, 'examples', name)
  if (spawnSync(process.execPath, [cli, 'build'], { cwd: dir, stdio: ['ignore', 'ignore', 'inherit'] }).status) {
    throw new Error(`winds build failed in examples/${name}`)
  }
  const assets = path.join(dir, 'dist/assets')
  const js = readdirSync(assets).filter((f) => f.endsWith('.js'))
  const size = js.reduce((sum, f) => sum + gzipSync(readFileSync(path.join(assets, f))).length, 0)
  over ||= size > budget
  console.log(`${name.padEnd(8)} ${(size / 1000).toFixed(2)} kB of ${budget / 1000} kB${size > budget ? ', over budget' : ''}`)
}
process.exitCode = over ? 1 : 0
