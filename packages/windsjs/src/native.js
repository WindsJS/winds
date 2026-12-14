// Loads the winds_napi addon built by `bun run build:native`.
import { createRequire } from 'node:module'

const file = `../native/winds.${process.platform}-${process.arch}.node`
let native
try {
  native = createRequire(import.meta.url)(file)
} catch (e) {
  throw new Error(`Winds compiler addon not found (${file}). Run \`bun run build:native\` in the repo root.`, { cause: e })
}

/** @type {(source: string, filename: string, autoImports?: Record<string, string>) => { js: string, css?: string, diagnostics: Array<{ code: string, message: string, help?: string, line: number, column: number, start: number, end: number }> }} */
export const compile = native.compile
