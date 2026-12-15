// What the adapters share: the element another framework renders into, and Winds children inside that framework.
// Each imports the runtime by its package name, so it shares one copy with the compiled components.
import { hydration, render_effect, scope, settle, template } from 'windsjs/internal'

const hosts: Record<string, () => Node> = {}

/** The element `framework` renders into: new, or while hydrating the one the server wrote, which is the same. */
export const host = (framework: string) =>
  (hosts[framework] ??= template(`<winds-${framework} style="display:contents"></winds-${framework}>`, 1))() as HTMLElement

/** Renders Winds `children` into `el`, an element the other framework made; returns what removes them. */
export function fill(el: Element, children: () => Node | null): () => void {
  // A framework that renders at once does so inside hydrate(), whose server HTML has no children here.
  const prev = hydration(null)
  try {
    return scope(() =>
      settle(() => {
        const node = children()
        if (node) el.append(node)
      }),
    )[1]
  } finally {
    hydration(prev)
  }
}

/** Calls `update` each time what `read` reads changes; returns what stops it. */
export function watch(read: () => unknown, update: () => void): () => void {
  let first = true
  return scope(() =>
    render_effect(() => {
      read()
      if (!first) update()
      first = false
    }),
  )[1]
}

/** The element Winds children go in, as markup for a framework that takes HTML. */
export const SLOT = '<winds-slot style="display:contents"></winds-slot>'
