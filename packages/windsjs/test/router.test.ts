import './dom.ts'
import { expect, test } from 'bun:test'
import { mkdirSync, rmSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { compile } from '../src/native.js'
import { findPages } from '../src/routes.js'
import { navigate } from '../src/runtime/index.ts'
import { start } from '../src/runtime/router.ts'

const pages = {
  '_layout.winds': `state typed = ''
<nav><a href="/">Home</a> <a href="/users/7?tab=posts">User</a> <span class="path">{route.path}</span></nav>
<input bind={typed} aria-label="Typed" />
<main><slot /></main>`,
  'index.winds': '<h1>Home</h1>',
  'users/new.winds': '<h1>New user</h1>',
  'users/[id].winds': `export async function load({ params, url }) {
  if (params.id === '0') throw { status: 404, message: 'No user 0' }
  return { name: \`User \${params.id}\`, tab: url.searchParams.get('tab') }
}
prop id: string
prop name: string
prop tab: string | null
<h1>{name}</h1><p class="id">{id} {tab}</p>`,
  'docs/[...path].winds': 'prop path: string\n<h1>Docs {path}</h1>',
  '_error.winds': 'prop status: number\nprop message: string\n<h1>{status}</h1><p class="message">{message}</p>',
}

/** Waits for `f` to hold, as a click starts a navigation that the test cannot await. */
async function until(f: () => boolean) {
  for (let i = 0; i < 100 && !f(); i++) await new Promise((r) => setTimeout(r, 2))
  expect(f()).toBe(true)
}

test('pages and layouts by file name: params, load(), error pages, links and the back button', async () => {
  const root = fileURLToPath(new URL('./.out/router/', import.meta.url))
  rmSync(root, { recursive: true, force: true })
  for (const [file, src] of Object.entries(pages)) {
    const out = compile(src, `src/pages/${file}`, {}, false)
    if (out.diagnostics.length) throw new Error(`${file}: ${JSON.stringify(out.diagnostics)}`)
    const js = path.join(root, 'src/pages', file.replace(/\.winds$/, '.js'))
    mkdirSync(path.dirname(js), { recursive: true })
    writeFileSync(js, out.js)
    writeFileSync(js.replace(/\.js$/, '.winds'), src)
  }

  const table = findPages(root)
  expect(table.routes.map((r) => r.path)).toEqual(['/', '/users/new', '/users/:id', '/docs/*path'])
  expect(table.routes[2]).toEqual({ path: '/users/:id', page: 'users/[id].winds', layouts: ['_layout.winds'] })
  expect(table.errors).toEqual([{ path: '/', page: '_error.winds', layouts: ['_layout.winds'] }])

  // One loader per file, as the generated entry has: a layout shared by two pages is one function.
  const loaders = new Map<string, () => Promise<any>>()
  const loader = (file: string) => {
    const url = pathToFileURL(path.join(root, 'src/pages', file.replace(/\.winds$/, '.js'))).href
    if (!loaders.has(file)) loaders.set(file, () => import(url))
    return loaders.get(file)!
  }
  const rows = (list: typeof table.routes) => list.map((r) => ({ path: r.path, page: loader(r.page), layouts: r.layouts.map(loader) }))

  document.body.innerHTML = '<div id="app"></div>'
  const app = document.getElementById('app')!
  const $ = (sel: string) => app.querySelector(sel) as HTMLElement
  history.replaceState(null, '', '/')
  await start({ routes: rows(table.routes), errors: rows(table.errors) }, app)
  expect($('h1').textContent).toBe('Home')
  expect($('.path').textContent).toBe('/')

  // The layout stays on screen, with its state, while the page inside it changes.
  const nav = $('nav')
  const typed = $('input') as HTMLInputElement
  typed.value = 'kept'
  typed.dispatchEvent(new Event('input', { bubbles: true }))
  $('a[href^="/users"]').click()
  await until(() => $('h1').textContent === 'User 7')
  expect(location.pathname + location.search).toBe('/users/7?tab=posts')
  expect($('.id').textContent).toBe('7 posts')
  expect($('.path').textContent).toBe('/users/7')
  expect($('nav')).toBe(nav)
  expect(($('input') as HTMLInputElement).value).toBe('kept')

  await navigate('/users/new')
  expect($('h1').textContent).toBe('New user')
  await navigate('/docs/a/b%20c')
  expect($('h1').textContent).toBe('Docs a/b c')

  // An error in load() shows the nearest _error.winds, inside its folder's layouts.
  await navigate('/users/0')
  expect($('h1').textContent).toBe('404')
  expect($('.message').textContent).toBe('No user 0')
  expect($('nav')).toBe(nav)

  // Back and forward show the page of the URL they arrive at; a URL with no page shows the error page.
  history.replaceState(null, '', '/nothing')
  dispatchEvent(new PopStateEvent('popstate', { state: null }))
  await until(() => $('.message')?.textContent === 'Not found')
  history.replaceState(null, '', '/users/3')
  dispatchEvent(new PopStateEvent('popstate', { state: null }))
  await until(() => $('h1').textContent === 'User 3')

  // Only the last of two navigations in flight is shown.
  await Promise.all([navigate('/users/1'), navigate('/')])
  expect($('h1').textContent).toBe('Home')
  expect(location.pathname).toBe('/')
  expect(app.querySelectorAll('nav').length).toBe(1)
})
