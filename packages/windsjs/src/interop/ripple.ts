// Ripple components in Winds markup: each prop is a tracked value that a Winds effect keeps up to date.
import { type Component, effect, mount, track } from 'ripple'
// What compiled Ripple components use to put an element in their block, so Ripple removes it with them.
// @ts-ignore: Ripple ships no types for this module.
import { append, template, tsrx_element } from 'ripple/internal/client'
import { own, render_effect, untrack } from 'windsjs/internal'
import { fill, host, SLOT } from './host.ts'

const slot = template(SLOT)

/** `Component` as a Winds component. The compiler calls this for a tag imported from a .tsrx file. */
export function ripple<P extends Record<string, any>>(Component: Component<P>): (props: P) => Node {
  return (props: any) => {
    const el = host('ripple')
    const cells = new Map<string, { value: [unknown] }>()
    for (const k of Object.keys(props)) {
      if (k === 'children') continue
      // Boxed, as track() takes a function for a derived value.
      const cell = track([untrack(() => props[k])] as [unknown])
      render_effect(() => {
        cell.value = [props[k]]
      })
      cells.set(k, cell)
    }
    const children =
      props.children &&
      tsrx_element((anchor: Node) => {
        const n = slot() as Element
        append(anchor, n)
        effect(() => fill(n, props.children))
      })
    const live = new Proxy(props, {
      get: (t, k) => (k === 'children' ? children : typeof k === 'string' && cells.has(k) ? cells.get(k)!.value[0] : t[k]),
    })
    // Called, not mounted with these props: mount() copies props that have children, which would stop the updates.
    own(mount(() => Component(live), { target: el }))
    return el
  }
}
