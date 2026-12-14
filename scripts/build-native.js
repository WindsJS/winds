// Builds the winds_napi addon into packages/windsjs/native/winds.<platform>-<arch>.node.
// Usage: node scripts/build-native.js [--release]
import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('..', import.meta.url))
const release = process.argv.includes('--release')
execFileSync('cargo', ['build', '-p', 'winds_napi', ...(release ? ['--release'] : [])], { cwd: root, stdio: 'inherit' })

const lib = { win32: 'winds_napi.dll', darwin: 'libwinds_napi.dylib' }[process.platform] ?? 'libwinds_napi.so'
const out = `${root}packages/windsjs/native`
mkdirSync(out, { recursive: true })
copyFileSync(`${root}target/${release ? 'release' : 'debug'}/${lib}`, `${out}/winds.${process.platform}-${process.arch}.node`)
console.log(`built ${out}/winds.${process.platform}-${process.arch}.node`)
