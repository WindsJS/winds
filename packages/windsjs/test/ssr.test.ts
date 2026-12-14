import './dom.ts'
import { beforeEach, expect, spyOn, test } from 'bun:test'
import { mkdirSync, writeFileSync } from 'node:fs'
import { compile } from '../src/native.js'
import { hydrate } from '../src/runtime/index.ts'
import { spread } from '../src/runtime/internal-server.ts'
import { render } from '../src/runtime/server.ts'

let run = 0
let target: HTMLElement

type Modules = Record<string, any>

/** Compiles components and stores (name → source; a lowercase name is a store) for the browser and for the server,
 *  and imports each one, as the Vite plugin would. */
async function load(files: Record<string, string>): Promise<{ client: Modules; server: Modules }> {
  const sides = { client: {} as Modules, server: {} as Modules }
  const auto = Object.fromEntries(Object.keys(files).map((name) => [name, `./${name}.js`]))
  for (const [side, mods] of Object.entries(sides)) {
    const dir = new URL(`./.out/ssr-${++run}/`, import.meta.url)
    mkdirSync(dir, { recursive: true })
    for (const [name, src] of Object.entries(files)) {
      const out = compile(src, `src/${/^[a-z]/.test(name) ? 'stores' : 'components'}/${name}.winds`, auto, false, side === 'server')
      if (out.diagnostics.length) throw new Error(`${name}: ${JSON.stringify(out.diagnostics)}`)
      writeFileSync(new URL(`${name}.js`, dir), out.js)
    }
    for (const name of Object.keys(files)) mods[name] = (await import(new URL(`${name}.js`, dir).href)).default
  }
  return sides
}

const $ = (sel: string) => target.querySelector(sel) as HTMLElement
const $$ = (sel: string) => [...target.querySelectorAll(sel)] as HTMLElement[]
const tick = () => new Promise((r) => setTimeout(r, 0))

beforeEach(() => {
  document.head.innerHTML = ''
  document.body.innerHTML = ''
  target = document.createElement('div')
  document.body.append(target)
})

test('hydrate() takes over the HTML the server rendered, keeping every node, and the page works', async () => {
  const { client, server } = await load({
    App: `
prop items: string[]
state count = 0
state show = true
state name = ''
<head><title>App {count}</title></head>
<h1>Count {count}</h1>
<input bind={name} />
<p>{name}</p>
<button class="add" onclick={count++}>Add</button>
<button class="toggle" onclick={show = !show}>Toggle</button>
@if (show) {
  <span class="on">on</span>
} @else {
  <span class="off">off</span>
}
<ul>
  @for (item of items; key item) {
    <li>{item}</li>
  } @empty {
    <li>none</li>
  }
</ul>
<Card title="T">inside {count}</Card>
@await (Promise.resolve(5)) {
  <i>wait</i>
} @then (v) {
  <b>{v}</b>
}`,
    Card: `
prop title: string
<section><h2>{title}</h2><slot /></section>`,
  })
  const props = { items: ['a', 'b'] }
  const page = render(server.App, props)
  expect(page.head).toBe('<!--[--><title>App 0</title><!--]-->')
  document.head.innerHTML = page.head
  target.innerHTML = page.html
  const before = [...target.querySelectorAll('*')]
  expect(target.textContent).toBe('Count 0AddToggleonabTinside 0wait')

  const dispose = hydrate(client.App, target, props)
  // The same elements, in the same order: none was made again.
  const after = [...target.querySelectorAll('*')]
  expect(after.length).toBe(before.length)
  expect(after.every((el, i) => el === before[i])).toBe(true)
  expect([...document.querySelectorAll('title')].map((t) => t.textContent)).toEqual(['App 0'])

  $('.add').click()
  expect($('h1').textContent).toBe('Count 1')
  expect($('section').textContent).toBe('Tinside 1')
  expect(document.title).toBe('App 1')
  // The server writes nothing for empty text; the text node hydrate() put in its place updates.
  const input = $('input') as HTMLInputElement
  input.value = 'Ann'
  input.dispatchEvent(new Event('input', { bubbles: true }))
  expect($('p').textContent).toBe('Ann')
  $('.toggle').click()
  expect($('.on')).toBeNull()
  expect($('.off').textContent).toBe('off')
  await tick()
  expect($('i')).toBeNull()
  expect($('b').textContent).toBe('5')
  expect($$('li').map((li) => li.textContent)).toEqual(['a', 'b'])

  dispose()
  expect(target.querySelector('*')).toBeNull()
  expect(document.querySelector('title')).toBeNull()
})

test('hydrate() mounts when the server rendered nothing', async () => {
  const { client } = await load({ App: '<p>fresh</p>' })
  hydrate(client.App, target)
  expect($('p').textContent).toBe('fresh')
})

test('hydrate() renders the page again when the server rendered something else', async () => {
  const { client, server } = await load({
    App: `
prop server = false
state count = 0
@if (server) {
  <p>from the server</p>
} @else {
  <button onclick={count++}>Count {count}</button>
}`,
  })
  target.innerHTML = render(server.App, { server: true }).html
  const warn = spyOn(console, 'warn').mockImplementation(() => {})
  try {
    hydrate(client.App, target)
    expect(warn).toHaveBeenCalledTimes(1)
  } finally {
    warn.mockRestore()
  }
  expect(target.textContent).toBe('Count 0')
  $('button').click()
  expect($('button').textContent).toBe('Count 1')
})

test('a spread on the server leaves out a name that would write markup of its own', () => {
  expect(spread({ title: 'ok', 'x onmouseover=alert(1)': 1, 'a"b': 2, 'c>': 3, 'd/': 4 })).toBe(' title="ok"')
})

test('each server render has stores of its own, so no request sees data from another', async () => {
  const { server } = await load({
    Page: `
prop name: string
visits.add(name)
<p>{visits.names.join(', ')} ({visits.count})</p>`,
    visits: `
state names: string[] = []
derived count = names.length
function add(name: string) {
  names.push(name)
}`,
  })
  expect(render(server.Page, { name: 'Ann' }).html).toBe('<!--[--><p>Ann (1)</p><!--]-->')
  expect(render(server.Page, { name: 'Bob' }).html).toBe('<!--[--><p>Bob (1)</p><!--]-->')
  expect(() => server.visits.names).toThrow('outside of a server render')
})
