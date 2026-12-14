// The blog from its own server, under Node and under Bun, and as static files: the HTML has the page,
// and the browser takes over the server's nodes instead of making new ones.
import { expect, test } from './fixtures.ts'

const builds = { node: 'E2E_BLOG_NODE', bun: 'E2E_BLOG_BUN', static: 'E2E_BLOG_STATIC' }

for (const [name, env] of Object.entries(builds)) {
  test.describe(name, () => {
    test.skip(() => !process.env[env], 'Bun is not installed.')
    const url = (p: string) => new URL(p, process.env[env]).href

    test('the HTML has the page, its title, and a status of 404 for a missing one', async ({ request }) => {
      const r = await request.get(url('/posts/stores'))
      expect(r.status()).toBe(200)
      const html = await r.text()
      expect(html).toContain('<title>Stores keep state between pages · Winds Blog</title>')
      expect(html).toContain('<h1>Stores keep state between pages</h1>')
      expect(html).toContain('<button>Like (0)</button>')
      const missing = await request.get(url('/posts/nope'))
      expect(missing.status()).toBe(404)
      expect(await missing.text()).toContain('Page not found')
    })

    test('the browser keeps the nodes the server sent, and the page works', async ({ page }) => {
      // The app's script waits until the nodes are in hand.
      let release!: () => void
      const gate = new Promise<void>((r) => (release = r))
      await page.route(/\/assets\/index-[^/]*\.js$/, async (route) => {
        await gate
        await route.continue()
      })
      await page.goto(url('/posts/stores'), { waitUntil: 'commit' })
      const h1 = await page.waitForSelector('h1')
      const header = await page.waitForSelector('header')
      release()
      // hydrate() takes the server's <head> content away, and the components add their own.
      await page.waitForFunction(() => ![...document.head.childNodes].some((n) => (n as Comment).data === '['))
      expect(await h1.evaluate((el) => el.isConnected)).toBe(true)
      await expect(page).toHaveTitle('Stores keep state between pages · Winds Blog')

      await page.getByRole('button', { name: 'Like (0)' }).click()
      await expect(page.getByRole('button', { name: 'Like (1)' })).toBeVisible()
      await page.getByRole('link', { name: 'All posts' }).click()
      await expect(page.getByRole('heading', { level: 1 })).toHaveText('Posts')
      await expect(page).toHaveTitle('Winds Blog')
      expect(await header.evaluate((el) => el.isConnected)).toBe(true)

      await page.unrouteAll()
      // A static page for / is the same file with any query; the browser renders what the query asks for.
      await page.goto(url('/?tag=news'))
      await expect(page.getByText('Tagged news.')).toBeVisible()
      await expect(page.locator('article')).toHaveCount(2)
      await page.goto(url('/posts/nope'))
      await expect(page.getByText('No post named nope')).toBeVisible()
    })
  })
}
