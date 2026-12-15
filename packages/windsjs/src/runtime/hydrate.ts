// Hydration: taking over the HTML the server rendered instead of making new nodes. It lives apart from internal.ts so
// that a bundle that never hydrates leaves it out; while hydrate() runs, it plugs into the DOM helpers there.
// The server writes <!--[-->…<!--]--> around each block and <!----> before each list item.
import { type Fn, type Hydrator, hydration, insert, type Item, mount, remove, settle, State } from './internal.ts'

/** The next server node to take. */
let cursor: Node | null = null

const is_open = (n: Node | null | undefined): n is Comment => n?.nodeType === 8 && (n as Comment).data === '['

/** The end marker of the server block that `start` opens; it remembers its start. */
function end_of(start: Node): Node {
  let n: Node | null = start
  for (let depth = 0; n; n = n.nextSibling) {
    const d = n.nodeType === 8 && (n as Comment).data
    if (d === '[') depth++
    else if (d === ']' && !--depth) break
  }
  ;(n as any).__s = start
  return n!
}

/** A server block counts as one node: its end marker. */
const skip = (n: Node | null) => (is_open(n) ? end_of(n) : n)

/** `n`, or an empty text node put before it when `n` should be text: the server writes nothing for empty text. */
function text_at(parent: Node, n: Node | null, text?: boolean): Node {
  if (!text || n?.nodeType === 3) return n!
  const t = document.createTextNode('')
  parent.insertBefore(t, n)
  return t
}

const walk: Hydrator = {
  child: (n, text) => text_at(n, skip(n.firstChild), text),

  next(n, k, text) {
    let p: Node | null = n
    while (k--) p = skip(p!.nextSibling)
    return text_at(n.parentNode!, p, text)
  },

  claim(root, flags) {
    let first: Node | null = null
    let last: Node | null = null
    for (let t = root.firstChild; t; t = t.nextSibling) {
      const n = text_at(cursor!.parentNode!, cursor, t.nodeType === 3)
      if (n?.nodeName !== t.nodeName)
        throw new Error(`winds: the server rendered ${n?.nodeName ?? 'nothing'} where this page has ${t.nodeName}.`)
      first ??= n
      last = skip(n)!
      cursor = last.nextSibling
    }
    return flags & 1 ? first! : ({ nodeType: 11, firstChild: first, lastChild: last } as unknown as Node)
  },

  at(anchor, fn) {
    const start: Node | null = (anchor as any).__s
    if (!start) {
      // A block that runs again makes new nodes.
      const prev = hydration(null)
      try {
        return fn()
      } finally {
        hydration(prev)
      }
    }
    ;(anchor as any).__s = null
    const prev = cursor
    cursor = start.nextSibling
    try {
      return fn()
    } finally {
      cursor = prev
    }
  },

  adopt(parent, arr, keys, render) {
    // The server's items in order. The comment before each one, which kept its text apart, goes.
    return arr.map((x, i): Item => {
      const sep = cursor as ChildNode
      cursor = sep.nextSibling
      sep.remove()
      const it: Item = { k: keys[i], item: new State(x), index: render?.length > 1 ? new State(i) : null, r: null, o: -1 }
      it.r = render && insert(parent, null, () => render(it.item, it.index))
      return it
    })
  },
}

/** Takes over what the server rendered for `Comp` in `target`, keeping its nodes; mounts when there is none. */
export function hydrate(Comp: (props: any) => Node, target: Node, props: Record<string, unknown> = {}): Fn {
  const start = [...target.childNodes].find(is_open)
  if (!start) return mount(Comp, target, props)
  // The components render their <head> content again.
  const head = [...document.head.childNodes].find(is_open)
  if (head) remove({ first: head, last: end_of(head), dispose: () => {} })
  const end = end_of(start)
  try {
    const r = settle(() => {
      const prev = hydration(walk)
      try {
        return walk.at(end, () => insert(target, end, () => Comp(props)))
      } finally {
        hydration(prev)
      }
    })
    return () => remove(r)
  } catch (e) {
    // The server rendered something else, such as a branch that depends on `window`: render the page again.
    console.warn('winds: the HTML from the server does not match this page, so the page was rendered again.', e)
    remove({ first: start, last: end, dispose: () => {} })
    return mount(Comp, target, props)
  }
}
