import './dom.ts'
import { beforeEach, expect, test } from 'bun:test'
import { mkdirSync, writeFileSync } from 'node:fs'
import { compile } from '../src/native.js'
import { mount } from '../src/runtime/index.ts'
import { hmr, state, store, user_effect } from '../src/runtime/internal.ts'

let run = 0
let target: HTMLElement

/** Compiles components and stores (name → source; the first is returned) and imports them like the Vite plugin would.
 *  A lowercase name is a store. */
async function load(files: Record<string, string>, hot = false): Promise<(props: any) => Node> {
  const dir = new URL(`./.out/${++run}/`, import.meta.url)
  mkdirSync(dir, { recursive: true })
  const auto = Object.fromEntries(Object.keys(files).map((name) => [name, `./${name}.js`]))
  for (const [name, src] of Object.entries(files)) {
    const out = compile(src, `src/${/^[a-z]/.test(name) ? 'stores' : 'components'}/${name}.winds`, auto, hot)
    if (out.diagnostics.length) throw new Error(`${name}: ${JSON.stringify(out.diagnostics)}`)
    writeFileSync(new URL(`${name}.js`, dir), out.js)
  }
  return (await import(new URL(`${Object.keys(files)[0]}.js`, dir).href)).default
}

const $ = (sel: string) => target.querySelector(sel) as HTMLElement
const $$ = (sel: string) => [...target.querySelectorAll(sel)] as HTMLElement[]
const input = (el: HTMLElement, type: string) => el.dispatchEvent(new Event(type, { bubbles: true }))

beforeEach(() => {
  document.body.innerHTML = ''
  target = document.createElement('div')
  document.body.append(target)
})

test('state, derived, delegated click, effect after mount and cleanup on dispose', async () => {
  const Counter = await load({
    Counter: `
prop log: string[]
state count = 0
derived double = count * 2
state btn: HTMLElement | undefined
effect {
  log.push(\`run \${count} \${btn?.isConnected}\`)
  return () => log.push('cleanup')
}
<button ref={btn} onclick={count++}>{count} / {double}</button>`,
  })
  const log: string[] = []
  const dispose = mount(Counter, target, { log })
  expect($('button').textContent).toBe('0 / 0')
  expect(log).toEqual(['run 0 true'])
  $('button').click()
  expect($('button').textContent).toBe('1 / 2')
  expect(log).toEqual(['run 0 true', 'cleanup', 'run 1 true'])
  dispose()
  expect(target.innerHTML).toBe('')
  expect(log.at(-1)).toBe('cleanup')
})

test('keyed @for moves nodes instead of recreating them, deep updates, @empty', async () => {
  const List = await load({
    List: `
prop items: { id: number; name: string }[]
<ul>
  @for (item of items; key item.id; index i) { <li>{i}:{item.name}</li> } @empty { <li>none</li> }
</ul>`,
  })
  const items = state([
    { id: 1, name: 'a' },
    { id: 2, name: 'b' },
    { id: 3, name: 'c' },
  ])
  mount(List, target, {
    get items() {
      return items.v
    },
  })
  const texts = () => $$('li').map((li) => li.textContent)
  expect(texts()).toEqual(['0:a', '1:b', '2:c'])
  const [a, b, c] = $$('li')
  const [x, y, z] = items.v
  items.v = [z, x, y]
  expect(texts()).toEqual(['0:c', '1:a', '2:b'])
  for (const [i, li] of [c, a, b].entries()) expect($$('li')[i]).toBe(li)
  items.v.push({ id: 4, name: 'd' })
  items.v[0].name = 'C'
  expect(texts()).toEqual(['0:C', '1:a', '2:b', '3:d'])
  expect($$('li')[0]).toBe(c)
  items.v.splice(1, 2)
  expect(texts()).toEqual(['0:C', '1:d'])
  items.v = []
  expect(texts()).toEqual(['none'])
})

test('keyed @for keeps the nodes around a change and clears without touching its siblings', async () => {
  const Rows = await load({
    Rows: `
prop items: { id: number; name: string }[]
<ul>
  <li>head</li>
  @for (item of items; key item.id) { <li>{item.name}</li> }
</ul>`,
  })
  const items = state([1, 2, 3, 4, 5].map((id) => ({ id, name: `${id}` })))
  mount(Rows, target, {
    get items() {
      return items.v
    },
  })
  const texts = () => $$('li').map((li) => li.textContent)
  const rows = () => $$('li').slice(1)
  const [n1, n2, n3, n4, n5] = rows()
  items.v[2] = { id: 9, name: '9' }
  expect(texts()).toEqual(['head', '1', '2', '9', '4', '5'])
  const n9 = rows()[2]
  expect(n9).not.toBe(n3)
  for (const [i, li] of [n1, n2, n9, n4, n5].entries()) expect(rows()[i]).toBe(li)
  const [a, b, c, d, e] = items.v
  items.v = [a, d, c, b, e]
  expect(texts()).toEqual(['head', '1', '4', '9', '2', '5'])
  for (const [i, li] of [n1, n4, n9, n2, n5].entries()) expect(rows()[i]).toBe(li)
  items.v = []
  expect(texts()).toEqual(['head'])
  items.v = [{ id: 7, name: '7' }]
  expect(texts()).toEqual(['head', '7'])
})

test('@for without a key matches items by identity, through their proxies', async () => {
  const Tags = await load({
    Tags: `
prop items: { name: string }[]
<p>
  @for (item of items) { <b>{item.name}</b> }
</p>`,
  })
  const items = state([{ name: 'a' }, { name: 'b' }, { name: 'c' }])
  mount(Tags, target, {
    get items() {
      return items.v
    },
  })
  const [a, b, c] = $$('b')
  items.v = items.v.slice().reverse()
  expect($$('b').map((el) => el.textContent)).toEqual(['c', 'b', 'a'])
  for (const [i, el] of [c, b, a].entries()) expect($$('b')[i]).toBe(el)
})

test('a state compared with the key re-runs only the rows of its old and new value', async () => {
  const List = await load({
    List: `
prop items: { id: number; name: string }[]
state selected = 0
function seen(id: number) {
  ;(globalThis as any).seen.push(id)
  return ''
}
<ul>
  @for (row of items; key row.id) {
    <li class={seen(row.id) + (selected === row.id ? 'on' : '')} onclick={selected = selected === row.id ? 0 : row.id}>{row.name}{row.id !== selected ? '' : '*'}</li>
  }
</ul>`,
  })
  const g = globalThis as any
  g.seen = []
  const items = state([1, 2, 3, 4].map((id) => ({ id, name: `r${id}` })))
  mount(List, target, {
    get items() {
      return items.v
    },
  })
  const on = () => $$('li').flatMap((li) => (li.className === 'on' ? [li.textContent] : []))
  const click = (i: number) => {
    g.seen = []
    $$('li')[i].click()
    return g.seen.sort()
  }
  expect(g.seen).toEqual([1, 2, 3, 4])
  expect(click(1)).toEqual([2])
  expect(on()).toEqual(['r2*'])
  expect(click(3)).toEqual([2, 4])
  expect(on()).toEqual(['r4*'])
  // A key changed in place is read again, so its row is still found.
  items.v[3].id = 40
  expect(on()).toEqual([])
  expect(click(3)).toEqual([40])
  expect(on()).toEqual(['r4*'])
  expect(click(3)).toEqual([40])
  expect(on()).toEqual([])
})

test('bind on text, checkbox and number inputs, @if/@else', async () => {
  const Form = await load({
    Form: `
state text = ''
state agree = false
state n = 1
<input class="t" bind={text} />
<input type="checkbox" bind={agree} />
<input type="number" bind={n} />
@if (agree) { <p>yes {text} {n + 1}</p> } @else { <p>no</p> }`,
  })
  mount(Form, target)
  expect($('p').textContent).toBe('no')
  const check = $('[type=checkbox]') as HTMLInputElement
  check.checked = true
  input(check, 'change')
  expect($('p').textContent).toBe('yes  2')
  const text = $('.t') as HTMLInputElement
  text.value = 'hi'
  input(text, 'input')
  const num = $('[type=number]') as HTMLInputElement
  num.value = '41'
  input(num, 'input')
  expect($('p').textContent).toBe('yes hi 42')
  check.checked = false
  input(check, 'change')
  expect($$('p').map((p) => p.textContent)).toEqual(['no'])
})

test('component props, two-way bind:prop, callback prop and slot', async () => {
  const Parent = await load({
    Parent: `
state v = 5
state picked = -1
<Child label="L" bind:value={v} onpick={(x) => picked = x}>kids {v}</Child>
<p>{v} {picked}</p>`,
    Child: `
prop label: string
prop value = 0
prop onpick?: (v: number) => void
<button onclick={value++}>{label}: {value}</button>
<span onclick={onpick?.(value)}><slot>empty</slot></span>`,
  })
  mount(Parent, target)
  expect($('button').textContent).toBe('L: 5')
  expect($('span').textContent).toBe('kids 5')
  $('button').click()
  expect($('button').textContent).toBe('L: 6')
  expect($('p').textContent).toBe('6 -1')
  expect($('span').textContent).toBe('kids 6')
  $('span').click()
  expect($('p').textContent).toBe('6 6')
})

test('@await shows pending, then the value or the error', async () => {
  const Wait = await load({
    Wait: `
prop p: Promise<string>
@await (p) { <i>wait</i> } @then (v) { <b>{v}</b> } @catch (e) { <u>{e.message}</u> }`,
  })
  const ok = Promise.resolve('done')
  mount(Wait, target, { p: ok })
  expect(target.textContent).toBe('wait')
  await ok
  expect($('b').textContent).toBe('done')
  const bad = Promise.reject(new Error('boom'))
  mount(Wait, target, { p: bad })
  await bad.catch(() => {})
  expect($('u').textContent).toBe('boom')
})

test('class, style and interpolated attributes; window listener removed on dispose', async () => {
  const Box = await load({
    Box: `
prop hit: () => void
state on = false
state n = 1
<window onkeydown={hit()} />
<p class={{ on }} style={{ color: on ? 'red' : 'blue' }} title="t-{n}" onclick={on = !on, n++}>x</p>
<style>p { margin: 0 }</style>`,
  })
  let hits = 0
  const dispose = mount(Box, target, { hit: () => hits++ })
  const p = $('p')
  expect(p.className).toMatch(/^w-\w+$/)
  expect(p.style.color).toBe('blue')
  expect(p.title).toBe('t-1')
  p.click()
  expect(p.className).toMatch(/^on w-\w+$/)
  expect(p.style.color).toBe('red')
  expect(p.title).toBe('t-2')
  window.dispatchEvent(new KeyboardEvent('keydown', { key: 'a' }))
  expect(hits).toBe(1)
  dispose()
  window.dispatchEvent(new KeyboardEvent('keydown', { key: 'a' }))
  expect(hits).toBe(1)
})

test('a hot update re-renders each instance in place and keeps its state', async () => {
  const v1 = await load({ Hot: `state count = 0\n<button onclick={count++}>v1 {count}</button>` }, true)
  const v2 = await load(
    { Hot: `state count = 0\nstate extra = 'new'\n<b>keep</b><button onclick={count++}>v2 {count} {extra}</button>` },
    true,
  )
  const Hot = hmr('test/Hot.winds', v1)
  mount(Hot, target)
  mount(Hot, target)
  $$('button')[1].click()
  $$('button')[1].click()
  const first = target.firstChild
  expect(hmr('test/Hot.winds', v2)).toBe(Hot)
  expect($$('button').map((b) => b.textContent)).toEqual(['v2 0 new', 'v2 2 new'])
  expect(target.firstChild).toBe(first)
  $$('button')[0].click()
  expect($$('button').map((b) => b.textContent)).toEqual(['v2 1 new', 'v2 2 new'])
})

test('a store is one object that every file reads and writes by name', async () => {
  const App = await load({
    App: `<Add /><Total />`,
    Add: `<button onclick={cart.add(2)}>add</button><button onclick={cart.items = []}>clear</button>`,
    Total: `<p>{cart.items.length} {cart.total}</p>`,
    cart: `
const log: string[] = []
state items: number[] = []
derived total = items.reduce((a, b) => a + b, 0)

function add(n: number) {
  items.push(n)
}

effect {
  log.push(\`total \${total}\`)
}`,
  })
  const cart = (await import(new URL(`./.out/${run}/cart.js`, import.meta.url).href)).default
  mount(App, target)
  expect($('p').textContent).toBe('0 0')
  $$('button')[0].click()
  $$('button')[0].click()
  expect($('p').textContent).toBe('2 4')
  $$('button')[1].click()
  expect($('p').textContent).toBe('0 0')
  cart.add(5)
  expect($('p').textContent).toBe('1 5')
  expect(cart.log).toEqual(['total 0', 'total 2', 'total 4', 'total 0', 'total 5'])
})

test('a new version of a store starts from the old values and stops the old effects', () => {
  const runs: string[] = []
  const make = (tag: string) => () => {
    const n = state(0, 'n')
    user_effect(() => {
      runs.push(`${tag} ${n.v}`)
      return () => runs.push(`${tag} stop`)
    })
    return {
      get n() {
        return n.v
      },
      set n(v) {
        n.v = v
      },
    }
  }
  const v1 = store(make('v1'), 'test/s.winds')
  v1.n = 5
  const v2 = store(make('v2'), 'test/s.winds')
  expect(v2.n).toBe(5)
  v1.n = 6
  // A cleanup runs before each re-run, and once more when the new version replaces v1.
  expect(runs).toEqual(['v1 0', 'v1 stop', 'v1 5', 'v2 5', 'v1 stop'])
  expect(store(make('plain')).n).toBe(0)
})
