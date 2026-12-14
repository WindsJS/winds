// The production builds of the examples and of a `winds new` project, used as a person would.
import { expect, test } from './fixtures.ts'

test('counter: a click updates the text and the derived value, with scoped styles', async ({ page }) => {
  await page.goto(process.env.E2E_COUNTER!)
  const button = page.getByRole('button')
  await expect(button).toHaveText('Clicked 0 times')
  await button.click()
  await expect(button).toHaveText('Clicked 1 time')
  await expect(page.getByText('Double: 2')).toBeVisible()
  await expect(button).toHaveClass(/^w-\w+$/)
  await expect(button).toHaveCSS('padding-top', '8px')
})

test('todomvc: add, complete, filter, edit and clear todos, which survive a reload', async ({ page }) => {
  await page.goto(process.env.E2E_TODOMVC!)
  const input = page.getByLabel('New todo')
  const labels = page.locator('.todo-list label')
  for (const title of ['one', 'two']) {
    await input.fill(title)
    await input.press('Enter')
  }
  await expect(labels).toHaveText(['one', 'two'])
  await expect(input).toHaveValue('')
  await expect(page.locator('.todo-count')).toHaveText('2 items left')

  await page.getByLabel('Done').first().check()
  await expect(page.locator('.todo-count')).toHaveText('1 item left')
  await expect(page.locator('li.completed')).toHaveCount(1)

  await page.getByRole('link', { name: 'Active' }).click()
  await expect(labels).toHaveText(['two'])
  await page.getByRole('link', { name: 'All' }).click()
  await expect(labels).toHaveText(['one', 'two'])

  await labels.nth(1).dblclick()
  const edit = page.getByLabel('Edit todo')
  await expect(edit).toBeFocused()
  await edit.fill('TWO')
  await edit.press('Enter')
  await expect(labels).toHaveText(['one', 'TWO'])

  await page.getByRole('button', { name: 'Clear completed' }).click()
  await expect(labels).toHaveText(['TWO'])
  await page.reload()
  await expect(labels).toHaveText(['TWO'])
})

test('a project from winds new builds and runs, with a page per file and a store shared by both', async ({ page }) => {
  await page.goto(process.env.E2E_NEW!)
  const heading = page.getByRole('heading')
  await expect(heading).toHaveText('Hello Winds')
  // Tailwind found the classes in the .winds files.
  await expect(page.getByRole('navigation')).toHaveCSS('display', 'flex')
  await expect(heading).toHaveCSS('font-size', '30px')
  await page.getByLabel('Name').fill('AI')
  await expect(heading).toHaveText('Hello AI')
  await page.getByRole('button').click()
  await expect(page.getByRole('button')).toHaveText('Clicked 2 times')
  await expect(page.getByText('Double: 4')).toBeVisible()

  await page.getByRole('link', { name: 'About' }).click()
  await expect(heading).toHaveText('About')
  await expect(page.getByText('Hello AI from another page')).toBeVisible()
  expect(new URL(page.url()).pathname).toBe('/about')
  await page.goBack()
  await expect(heading).toHaveText('Hello AI')

  await page.goto(new URL('/missing', process.env.E2E_NEW!).href)
  await expect(heading).toHaveText('404 Not found')
})

test('blog: links, params, load(), a lasting layout, the back button and error pages', async ({ page }) => {
  const base = process.env.E2E_BLOG!
  await page.goto(base)
  const heading = page.getByRole('heading', { level: 1 })
  await expect(heading).toHaveText('Posts')
  await expect(page.locator('article')).toHaveCount(3)
  // A full load would lose this mark, and a new layout would lose the one on the header.
  await page.evaluate(() => Object.assign(window, { marker: 1 }))
  await page.locator('header').evaluate((h) => Object.assign(h, { marker: 1 }))

  await page.getByRole('link', { name: '#guide' }).first().click()
  await expect(page.getByText('Tagged guide.')).toBeVisible()
  await expect(page.locator('article')).toHaveCount(2)

  await page.getByRole('link', { name: 'Pages are files' }).click()
  await expect(heading).toHaveText('Pages are files')
  expect(new URL(page.url()).pathname).toBe('/posts/pages-are-files')
  await page.getByRole('button', { name: 'Like (0)' }).click()
  await expect(page.getByRole('button', { name: 'Like (1)' })).toBeVisible()

  const about = page.getByRole('link', { name: 'About' })
  await about.click()
  await expect(heading).toHaveText('About')
  await expect(about).toHaveClass(/active/)
  await page.getByRole('button', { name: 'Read the first post' }).click()
  await expect(heading).toHaveText('Hello, Winds')

  await page.goBack()
  await expect(heading).toHaveText('About')
  await page.goBack()
  await expect(heading).toHaveText('Pages are files')
  await expect(page.getByRole('button', { name: 'Like (1)' })).toBeVisible()
  expect(await page.evaluate(() => (window as any).marker)).toBe(1)
  expect(await page.locator('header').evaluate((h: any) => h.marker)).toBe(1)

  await page.goto(new URL('/posts/nope', base).href)
  await expect(heading).toHaveText('Page not found')
  await expect(page.getByText('No post named nope')).toBeVisible()
  await page.getByRole('link', { name: 'Back to the posts' }).click()
  await expect(heading).toHaveText('Posts')
  await page.goto(new URL('/no/such/page', base).href)
  await expect(page.getByText('Not found', { exact: true })).toBeVisible()
})
