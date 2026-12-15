// Loads the winds_napi addon built by `bun run build:native`.
import { createRequire } from 'node:module'

const file = `../native/winds.${process.platform}-${process.arch}.node`
let native
try {
  native = createRequire(import.meta.url)(file)
} catch (e) {
  throw new Error(`Winds compiler addon not found (${file}). Run \`bun run build:native\` in the repo root.`, { cause: e })
}

/** `start` and `end` are byte offsets; `fix` holds the edits that fix it, applied together. @typedef {{ code: string, message: string, help?: string, line: number, column: number, start: number, end: number, fixable: boolean, fix: Array<{ start: number, end: number, text: string }> }} Diagnostic */

/** `map` is source map JSON from `js` to the source. `hmr` adds hot updates for the dev server; `ssr` compiles for the server. @type {(source: string, filename: string, autoImports?: Record<string, string>, hmr?: boolean, ssr?: boolean) => { js: string, map?: string, css?: string, diagnostics: Diagnostic[] }} */
export const compile = native.compile

/** The formatted file, or no code and the diagnostics that keep it from being formatted. @type {(source: string) => { code?: string, diagnostics: Diagnostic[] }} */
export const format = native.format

/** Everything wrong with one file: syntax, compiler checks, lint rules and formatting. @type {(source: string, filename: string, autoImports?: Record<string, string>) => Diagnostic[]} */
export const check = native.check

/** The file with every safe fix applied and formatted, and the problems left in it. @type {(source: string, filename: string, autoImports?: Record<string, string>) => { code: string, diagnostics: Diagnostic[] }} */
export const fix = native.fix

/** One file as TypeScript for winds check, and `[offset in code, offset in source, length]` byte triples for each piece copied from the source; null when it does not parse. @type {(source: string, filename: string, autoImports?: Record<string, string>) => { code: string, segs: number[] } | null} */
export const types = native.types

/** The language reference written for AI agents (spec/llms.txt). @type {() => string} */
export const docs = native.docs

/** The documentation of a diagnostic code such as `W0304`, or null for an unknown code. @type {(code: string) => string | null} */
export const explain = native.explain
