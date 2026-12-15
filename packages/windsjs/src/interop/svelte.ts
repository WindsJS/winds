// Svelte components in Winds markup: each prop read subscribes the Svelte effect that reads it to the Winds prop.
import { type Component, createRawSnippet, mount, unmount } from 'svelte'
import { createSubscriber } from 'svelte/reactivity'
import { own, untrack } from 'windsjs/internal'
import { fill, host, SLOT, watch } from './host.ts'

/** `Component` as a Winds component. The compiler calls this for a tag imported from a .svelte file. */
export function svelte<P extends Record<string, any>>(Component: Component<P>): (props: P) => Node {
  return (props: any) => {
    const el = host('svelte')
    const subscribers = new Map<string, () => void>()
    const children =
      props.children && createRawSnippet(() => ({ render: () => SLOT, setup: (n: Element) => fill(n, props.children) }))
    // Writes go to the Winds props, so `bind:value` meets Svelte's `$bindable`.
    const live = new Proxy(props, {
      get(t, k) {
        if (k === 'children') return children
        if (typeof k === 'string') {
          let subscribe = subscribers.get(k)
          if (!subscribe) subscribers.set(k, (subscribe = createSubscriber((update) => watch(() => t[k], update))))
          subscribe()
        }
        return untrack(() => t[k])
      },
    })
    const app = mount(Component, { target: el, props: live })
    own(() => unmount(app))
    return el
  }
}
