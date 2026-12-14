// Project conventions shared by the Vite plugin and the CLI.
import { readdirSync } from 'node:fs'
import path from 'node:path'

export const norm = (p) => p.replaceAll('\\', '/')

/** Component name → import path, for every .winds file under `root`/src/components. */
export function findComponents(root) {
  const found = {}
  let files = []
  try {
    files = readdirSync(path.join(root, 'src/components'), { recursive: true })
  } catch {}
  for (const f of files) {
    if (!f.endsWith('.winds')) continue
    const name = path.basename(f, '.winds')
    const url = '/src/components/' + norm(f)
    if (found[name]) console.warn(`[winds] Two components named ${name}: ${found[name]} and ${url}`)
    found[name] = url
  }
  return found
}
