// The `browser` of a spec is headless Chromium or obscura (https://github.com/h4ckf0r0day/obscura),
// which runs its own engine on V8 and speaks CDP, so Playwright drives both the same way.
import { spawn } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { test as base, chromium } from '@playwright/test'
import { dir } from '../scripts/obscura.js'

export type Engine = 'chromium' | 'obscura'

const obscura = process.env.OBSCURA_BIN ?? path.join(dir, process.platform === 'win32' ? 'obscura.exe' : 'obscura')

export const test = base.extend<{ installed: void }, { engine: Engine }>({
  engine: ['chromium', { option: true, scope: 'worker' }],
  installed: [
    async ({ engine }, use, info) => {
      info.skip(engine === 'obscura' && !existsSync(obscura), 'obscura is not installed: run `bun run e2e:install`.')
      await use()
    },
    { auto: true },
  ],
  browser: [
    async ({ engine }, use) => {
      if (engine === 'chromium') {
        const browser = await chromium.launch()
        await use(browser)
        return browser.close()
      }
      // Port 0 picks a free port; obscura writes the address it bound to the ready file.
      const tmp = mkdtempSync(path.join(tmpdir(), 'obscura-'))
      const ready = path.join(tmp, 'ready.json')
      const args = ['serve', '--port', '0', '--ready-file', ready, '--allow-private-network', '--quiet']
      const server = spawn(obscura, args, { stdio: 'ignore' })
      try {
        for (let i = 0; !existsSync(ready); i++) {
          if (i === 150 || server.exitCode !== null) throw new Error(`obscura did not start (exit code ${server.exitCode}).`)
          await new Promise((r) => setTimeout(r, 100))
        }
        const { host, port, websocket_path } = JSON.parse(readFileSync(ready, 'utf8'))
        const browser = await chromium.connectOverCDP(`ws://${host}:${port}${websocket_path}`)
        await use(browser)
        await browser.close()
      } finally {
        server.kill()
        rmSync(tmp, { recursive: true, force: true })
      }
    },
    { scope: 'worker' },
  ],
})

export { expect } from '@playwright/test'
