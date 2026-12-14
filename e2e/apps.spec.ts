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

test('a project from winds new builds and runs', async ({ page }) => {
  await page.goto(process.env.E2E_NEW!)
  const heading = page.getByRole('heading')
  await expect(heading).toHaveText('Hello Winds')
  await page.getByLabel('Name').fill('AI')
  await expect(heading).toHaveText('Hello AI')
  await page.getByRole('button').click()
  await expect(page.getByRole('button')).toHaveText('Clicked 2 times')
  await expect(page.getByText('Double: 4')).toBeVisible()
})
