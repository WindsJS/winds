import './dom.ts'
import { expect, test } from 'bun:test'
import { mkdirSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { build } from 'vite'
import winds from '../src/vite.js'

test('examples/todomvc builds with the Vite plugin and works', async () => {
  const root = fileURLToPath(new URL('../../../examples/todomvc', import.meta.url))
  const { output }: any = await build({ root, configFile: false, logLevel: 'silent', plugins: [winds()], build: { write: false } })
  const css = output.find((f: any) => f.fileName.endsWith('.css')).source
  expect(css).toMatch(/\.todo-list\.w-\w+\{/)
  expect(css).toContain('body{')

  document.body.innerHTML = '<div id="app"></div>'
  localStorage.clear()
  const file = new URL('./.out/todomvc.js', import.meta.url)
  mkdirSync(new URL('.', file), { recursive: true })
  writeFileSync(file, output.find((f: any) => f.type === 'chunk' && f.isEntry).code)
  await import(file.href)

  const app = document.getElementById('app')!
  const q = (s: string) => app.querySelector(s) as HTMLInputElement
  const labels = () => [...app.querySelectorAll('.todo-list label')].map((l) => l.textContent)
  const fire = (el: Element, type: string, init: object = {}) =>
    el.dispatchEvent(new KeyboardEvent(type, { bubbles: true, ...init }))
  const add = (text: string) => {
    q('.new-todo').value = text
    fire(q('.new-todo'), 'input')
    fire(q('.new-todo'), 'keydown', { key: 'Enter' })
  }

  expect(q('main')).toBeNull()
  add('one')
  add('two')
  expect(labels()).toEqual(['one', 'two'])
  expect(q('.new-todo').value).toBe('')
  expect(q('.todo-count').textContent).toBe('2 items left')

  q('.toggle').checked = true
  fire(q('.toggle'), 'change')
  expect(q('.todo-count').textContent).toBe('1 item left')
  expect(app.querySelectorAll('.todo-list li.completed').length).toBe(1)

  location.hash = '#/active'
  window.dispatchEvent(new Event('hashchange'))
  expect(labels()).toEqual(['two'])
  location.hash = '#/'
  window.dispatchEvent(new Event('hashchange'))

  fire(app.querySelectorAll('.todo-list label')[1], 'dblclick')
  q('.edit').value = 'TWO'
  fire(q('.edit'), 'input')
  fire(q('.edit'), 'keydown', { key: 'Enter' })
  expect(q('.edit')).toBeNull()
  expect(labels()).toEqual(['one', 'TWO'])

  q('.clear-completed').click()
  expect(labels()).toEqual(['TWO'])
  expect(JSON.parse(localStorage.getItem('todos-winds')!)).toMatchObject([{ title: 'TWO', done: false }])

  q('.destroy').click()
  expect(q('main')).toBeNull()
})

test('the build source map points into the .winds files', async () => {
  const root = fileURLToPath(new URL('../../../examples/counter', import.meta.url))
  const { output }: any = await build({
    root,
    configFile: false,
    logLevel: 'silent',
    plugins: [winds()],
    build: { write: false, sourcemap: true, minify: false },
  })
  const map = JSON.parse(output.find((f: any) => f.fileName.endsWith('.js.map')).source)
  const i = map.sources.findIndex((s: string) => s.endsWith('src/App.winds'))
  expect(i).toBeGreaterThan(-1)
  expect(map.sourcesContent[i]).toContain('state count = 0')
})
