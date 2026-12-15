// A Winds page with components of React, Vue, Svelte and Ripple: Winds state goes in as props and comes
// back through events and bindings, and Winds markup renders inside each. Served as a single-page app,
// and from its own server, whose HTML the browser takes over.
import { expect, test } from './fixtures.ts'

const builds = { spa: 'E2E_INTEROP', ssr: 'E2E_INTEROP_SSR' }

for (const [name, env] of Object.entries(builds)) {
  test.describe(name, () => {
    test('each framework renders the state of the page, and changes it', async ({ page }) => {
      const problems: string[] = []
      page.on('console', (m) => (m.type() === 'error' || m.type() === 'warning') && problems.push(m.text()))
      page.on('pageerror', (e) => problems.push(e.message))
      await page.goto(process.env[env]!)
      const state = page.locator('#state')
      await expect(state).toHaveText('Winds has 0, switch off')
      for (const f of ['React', 'Vue', 'Svelte', 'Ripple']) await expect(page.getByText(`Winds inside ${f}`)).toBeAttached()

      await page.getByRole('button', { name: 'React likes: 0' }).click()
      await expect(state).toHaveText('Winds has 1, switch off')
      await expect(page.locator('.svelte output')).toHaveText('1')
      await expect(page.locator('.ripple')).toContainText('Ripple sees: 1')

      await page.getByRole('button', { name: 'Svelte +2' }).click()
      await expect(state).toHaveText('Winds has 3, switch off')
      await expect(page.getByRole('button', { name: 'React likes: 3' })).toBeVisible()

      await page.locator('.vue input').check()
      await expect(state).toHaveText('Winds has 3, switch on')

      await page.locator('#reset').click()
      await expect(state).toHaveText('Winds has 0, switch on')
      await expect(page.locator('.ripple')).toContainText('Ripple sees: 0')
      await expect(page.locator('.svelte output')).toHaveText('0')
      expect(problems).toEqual([])
    })
  })
}

test('the server sends the page with an empty element for each component of another framework', async ({ request }) => {
  const html = await (await request.get(process.env.E2E_INTEROP_SSR!)).text()
  expect(html).toContain('<h1>One page, four frameworks</h1>')
  for (const f of ['react', 'vue', 'svelte', 'ripple']) expect(html).toContain(`<winds-${f} style="display:contents"></winds-${f}>`)
})
