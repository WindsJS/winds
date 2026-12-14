// Hot updates on the dev server: an edit changes the page in place and keeps its state.
import { cpSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { createServer, type ViteDevServer } from 'vite'
import winds from '../packages/windsjs/src/vite.js'
import { expect, test } from './fixtures.ts'
import { link } from './setup.ts'

let server: ViteDevServer
let app: string

// shortcut: obscura v0.2.9's WebSocket is a stub that opens but carries no message, so Vite cannot push an update; run on obscura once it has real sockets.
test.skip(({ engine }) => engine === 'obscura', 'obscura has no working WebSocket, which Vite needs to push updates.')

test.beforeAll(async ({}, info) => {
  // Each browser edits its own copy of the counter example.
  const root = fileURLToPath(new URL(`.hmr/${info.project.name}/`, import.meta.url))
  rmSync(root, { recursive: true, force: true })
  const example = fileURLToPath(new URL('../examples/counter', import.meta.url))
  cpSync(example, root, { recursive: true, filter: (src) => !src.includes('node_modules') })
  link(root)
  app = path.join(root, 'src/App.winds')
  server = await createServer({
    root,
    configFile: false,
    logLevel: 'warn',
    plugins: [winds()],
    server: { host: '127.0.0.1', port: 0 },
  })
  await server.listen()
})

test.afterAll(() => server?.close())

const edit = (from: string, to: string) => {
  const source = readFileSync(app, 'utf8')
  expect(source).toContain(from)
  writeFileSync(app, source.replace(from, to))
}

test('an edit re-renders the component in place, and a style edit only swaps the CSS', async ({ page }) => {
  await page.goto(server.resolvedUrls!.local[0])
  const button = page.getByRole('button')
  await button.click()
  await button.click()
  await expect(button).toHaveText('Clicked 2 times')
  // A full reload would lose these.
  await page.evaluate(() => Object.assign(window, { marker: 1 }))

  edit('Clicked {count}', 'Pressed {count}')
  await expect(button).toHaveText('Pressed 2 times')
  await expect(page.getByText('Double: 4')).toBeVisible()
  expect(await page.evaluate(() => (window as any).marker)).toBe(1)

  await button.evaluate((b) => Object.assign(b, { marker: 1 }))
  edit('padding: 0.5rem 1rem;', 'padding: 3px 1rem;')
  await expect(button).toHaveCSS('padding-top', '3px')
  expect(await button.evaluate((b: any) => b.marker)).toBe(1)
  await expect(button).toHaveText('Pressed 2 times')
})
