// React components in Winds markup: a root in the host element, rendered again when a prop changes.
import { type ComponentType, createElement } from 'react'
import { createRoot } from 'react-dom/client'
import { own, render_effect } from 'windsjs/internal'
import { fill, host } from './host.ts'

/** `Component` as a Winds component. The compiler calls this for a tag imported from a .jsx or .tsx file. */
export function react<P extends object>(Component: ComponentType<P>): (props: P) => Node {
  return (props: any) => {
    const el = host('react')
    const root = createRoot(el)
    // One element for the whole life of the root, so React keeps the Winds children between renders.
    const children =
      props.children &&
      createElement('winds-slot', { style: { display: 'contents' }, ref: (n: Element) => fill(n, props.children) })
    render_effect(() => root.render(createElement(Component, { ...props, children })))
    own(() => root.unmount())
    return el
  }
}
