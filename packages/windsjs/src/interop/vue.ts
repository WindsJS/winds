// Vue components in Winds markup: an app in the host element, whose props are a reactive copy of the Winds props.
import { createApp, h, shallowReactive } from 'vue'
import { own, render_effect } from 'windsjs/internal'
import { fill, host } from './host.ts'

/** `Component` as a Winds component. The compiler calls this for a tag imported from a .vue file. */
export function vue(Component: any): (props: Record<string, any>) => Node {
  return (props) => {
    const el = host('vue')
    const state = shallowReactive<Record<string, any>>({})
    // `bind:name` is Vue's `v-model:name`: the component emits `update:name`.
    for (const k of Object.keys(props))
      if (Object.getOwnPropertyDescriptor(props, k)?.set) state[`onUpdate:${k}`] = (v: unknown) => (props[k] = v)
    render_effect(() => {
      for (const k of Object.keys(props)) if (k !== 'children') state[k] = props[k]
    })
    const slots = props.children && {
      default: () =>
        h('winds-slot', {
          style: 'display:contents',
          onVnodeMounted: (v: any) => (v.el.$$dispose = fill(v.el, props.children)),
          onVnodeBeforeUnmount: (v: any) => v.el.$$dispose?.(),
        }),
    }
    const app = createApp({ render: () => h(Component, state, slots) })
    app.mount(el)
    own(() => app.unmount())
    return el
  }
}
