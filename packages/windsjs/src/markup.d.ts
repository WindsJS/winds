// What `winds check` declares for the TypeScript it writes for each .winds file (crates/winds_compiler/src/types.rs).
// Each markup expression becomes a call of one of these, so TypeScript checks it the way the runtime uses it.

/** A snippet, as `Snippet` in index.ts: it receives each argument as a function that reads it. */
type $$Snippet<A extends unknown[] = []> = (...args: { [K in keyof A]: () => A[K] }) => Node | null
/** The parameters a snippet's body sees, for the snippet type `S`. */
type $$Args<S> = 0 extends 1 & S
  ? any[]
  : S extends (...args: infer A) => any
    ? { [K in keyof A]: A[K] extends () => infer R ? R : never }
    : any[]
/** The type of prop `K` of component `C`, which a snippet passed to it must have. */
type $$Prop<C, K extends string> = C extends (props: infer P) => any
  ? K extends keyof P
    ? NonNullable<P[K]>
    : $$Snippet<any[]>
  : $$Snippet<any[]>
type $$El<K extends string> = K extends keyof HTMLElementTagNameMap
  ? HTMLElementTagNameMap[K]
  : K extends keyof SVGElementTagNameMap
    ? SVGElementTagNameMap[K]
    : HTMLElement & Record<string, any>
type $$Events<T> = T extends Window
  ? WindowEventMap
  : T extends Document
    ? DocumentEventMap
    : T extends SVGElement
      ? SVGElementEventMap
      : HTMLElementEventMap
/** What the router passes to a page's `load`. */
type $$Load = { params: Record<string, string>; url: URL; fetch: typeof fetch }

// Written out, not as an alias, so messages name the event type. Delegated events still get `currentTarget`.
declare function $$on<K extends string, T>(
  handler: ((event: (K extends keyof $$Events<T> ? $$Events<T>[K] : Event) & { currentTarget: T }) => unknown) | null | undefined,
): void
declare function $$el<K extends string>(): $$El<K>
// The argument says what the element writes; the assignment checks that the bound name can be written.
declare function $$text(value: string | null | undefined): any
declare function $$number(value: number | null | undefined): any
declare function $$checked(value: boolean | readonly unknown[] | null | undefined): any
declare function $$list<T>(list: Iterable<T> | ArrayLike<T> | null | undefined): T[]
declare function $$await<T>(promise: T, then?: (value: Awaited<T>) => void, error?: (error: any) => void): void
declare function $$local<A extends unknown[]>(snippet: (...args: A) => void): $$Snippet<A>
declare function $$snippet<S>(snippet: (...args: $$Args<S>) => void): S
declare function $$component<P>(component: (props: P) => unknown, props: NoInfer<P>): void
declare function $$str(...parts: unknown[]): string
/** A Svelte, Vue or Ripple component, which its adapter renders: its props are not checked. */
declare function $$foreign(component: unknown): (props: any) => unknown
// What these files export is any, unless the framework's own types say more.
declare module '*.svelte'
declare module '*.vue'
declare module '*.tsrx'
