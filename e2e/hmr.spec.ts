// Hot updates on the dev server: an edit changes the page in place and keeps its state.
import { readFileSync, rmSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { createServer, type ViteDevServer } from 'vite'
import winds, { tailwind } from '../packages/windsjs/src/vite.js'
import { expect, test } from './fixtures.ts'
import { link, winds as cli } from './setup.ts'

let server: ViteDevServer
let root: string

// shortcut: obscura v0.2.9's WebSocket is a stub that opens but carries no message, so Vite cannot push an update; run on obscura once it has real sockets.
test.skip(({ engine }) => engine === 'obscura', 'obscura has no working WebSocket, which Vite needs to push updates.')

test.beforeAll(async ({}, info) => {
  // Each browser edits its own new project.
  root = fileURLToPath(new URL(`.hmr/${info.project.name}/`, import.meta.url))
  rmSync(root, { recursive: true, force: true })
  cli('new', root)
  link(root)
  server = await createServer({
    root,
    configFile: false,
    logLevel: 'warn',
    plugins: [winds(), tailwind(root)],
    server: { host: '127.0.0.1', port: 0 },
  })
  await server.listen()
})

test.afterAll(() => server?.close())

const edit = (file: string, from: string, to: string) => {
  const source = readFileSync(path.join(root, file), 'utf8')
  expect(source).toContain(from)
  writeFileSync(path.join(root, file), source.replace(from, to))
}

/** Sets `window.marker`, which a full reload would lose. */
const mark = (page: import('@playwright/test').Page) => page.evaluate(() => Object.assign(window, { marker: 1 }))
const marked = (page: import('@playwright/test').Page) => page.evaluate(() => (window as any).marker)

test('an edit re-renders the component in place, and a style edit only swaps the CSS', async ({ page }) => {
  await page.goto(server.resolvedUrls!.local[0])
  const button = page.getByRole('button')
  await button.click()
  await expect(button).toHaveText('Clicked 2 times')
  await mark(page)

  edit('src/components/Counter.winds', 'Clicked {count}', 'Pressed {count}')
  await expect(button).toHaveText('Pressed 2 times')
  await expect(page.getByText('Double: 4')).toBeVisible()
  expect(await marked(page)).toBe(1)

  // A Tailwind class that no file used before reaches the CSS.
  edit('src/components/Counter.winds', 'px-3', 'px-6')
  await expect(button).toHaveCSS('padding-left', '24px')
  await expect(button).toHaveText('Pressed 2 times')
  expect(await marked(page)).toBe(1)

  // The counter lives inside the layout: re-rendering the layout would reset it.
  const main = page.getByRole('main')
  await main.evaluate((m) => Object.assign(m, { marker: 1 }))
  edit('src/pages/_layout.winds', 'max-width: 32rem;', 'max-width: 300px;')
  await expect(main).toHaveCSS('max-width', '300px')
  expect(await main.evaluate((m: any) => m.marker)).toBe(1)
  await expect(button).toHaveText('Pressed 2 times')
})

test('a store edit runs its new code and keeps its state', async ({ page }) => {
  await page.goto(server.resolvedUrls!.local[0])
  await page.getByLabel('Name').fill('AI')
  await expect(page.getByRole('heading')).toHaveText('Hello AI')
  await mark(page)

  edit('src/stores/user.winds', 'Hello ${name}', 'Hi ${name}')
  await expect(page.getByRole('heading')).toHaveText('Hi AI')
  await expect(page.getByLabel('Name')).toHaveValue('AI')
  expect(await marked(page)).toBe(1)
})

test('a new page is served without a restart', async ({ page }) => {
  await page.goto(server.resolvedUrls!.local[0])
  writeFileSync(path.join(root, 'src/pages/contact.winds'), '<h1>Contact</h1>\n')
  // The page appears once the watcher has seen the file.
  await expect(async () => {
    await page.goto(new URL('/contact', server.resolvedUrls!.local[0]).href)
    await expect(page.getByRole('heading')).toHaveText('Contact', { timeout: 1000 })
  }).toPass()
})
