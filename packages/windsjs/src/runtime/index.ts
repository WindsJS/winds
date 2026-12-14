export { mount, untrack } from './internal.ts'

/** Type of a `@snippet` passed as a prop: `prop row: Snippet<[Item]>`. */
export type Snippet<A extends unknown[] = []> = (...args: { [K in keyof A]: () => A[K] }) => Node | null
