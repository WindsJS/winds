// Downloads obscura (https://github.com/h4ckf0r0day/obscura), the headless browser that the e2e
// tests run on beside Chromium, into .cache/obscura/<version>. The archive must match its sha256.
// Usage: node scripts/obscura.js
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, mkdtempSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

export const VERSION = 'v0.2.9'
const ASSETS = {
  'win32-x64': ['obscura-x86_64-windows.zip', '3f0b770e5eee4aa2f3de8c0fff871cab47f5ec3c315312f7659b420acc9554e9'],
  'linux-x64': ['obscura-x86_64-linux.tar.gz', 'c96b3997f6a9993b113d3f680d4c0799583dace51bc6329803b34d9ec9c71b25'],
  'linux-arm64': ['obscura-aarch64-linux.tar.gz', 'ef709abd0ebe8f1c777c8bf6b143420a9469a4982e3426f3eb626adcf029a527'],
  'darwin-x64': ['obscura-x86_64-macos.tar.gz', '0d5a69b6a6cdecb3632df354962fe539f51640b8e0b8f79476a9134ceab817ef'],
  'darwin-arm64': ['obscura-aarch64-macos.tar.gz', '4b3dbc9326c935954c6e7f7f119d5e0919b7e9c8647e713f415b87bd036813ca'],
}
export const dir = fileURLToPath(new URL(`../.cache/obscura/${VERSION}`, import.meta.url))

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) await download()

async function download() {
  if (existsSync(dir)) return console.log(`obscura ${VERSION} is in ${dir}`)
  const asset = ASSETS[`${process.platform}-${process.arch}`]
  if (!asset) throw new Error(`obscura has no build for ${process.platform}-${process.arch}.`)
  const [name, sha256] = asset
  const res = await fetch(`https://github.com/h4ckf0r0day/obscura/releases/download/${VERSION}/${name}`)
  if (!res.ok) throw new Error(`Downloading ${name} failed: ${res.status} ${res.statusText}`)
  const bytes = Buffer.from(await res.arrayBuffer())
  const got = createHash('sha256').update(bytes).digest('hex')
  if (got !== sha256) throw new Error(`${name} has sha256 ${got}, not the pinned ${sha256}.`)

  // The archive and its files each get a new, empty folder; the files move into place when complete.
  mkdirSync(path.dirname(dir), { recursive: true })
  const download = mkdtempSync(`${dir}-download-`)
  const files = mkdtempSync(`${dir}-files-`)
  try {
    const archive = path.join(download, name)
    writeFileSync(archive, bytes)
    // Windows' own bsdtar reads zip files; a tar from Git or MSYS earlier in PATH does not.
    const tar = process.platform === 'win32' ? path.join(process.env.SystemRoot ?? 'C:\\Windows', 'System32', 'tar.exe') : 'tar'
    execFileSync(tar, ['-xf', archive, '-C', files], { stdio: 'inherit' })
    renameSync(files, dir)
  } finally {
    rmSync(download, { recursive: true, force: true })
    rmSync(files, { recursive: true, force: true })
  }
  console.log(`obscura ${VERSION} is in ${dir}`)
}
