#!/usr/bin/env node
// winds dev | build | preview: Vite with the Winds plugin. A vite.config file is optional.
import { existsSync } from 'node:fs'
import { build, createServer, preview } from 'vite'
import winds from './vite.js'

const cmd = process.argv[2] ?? 'dev'
const own = ['js', 'mjs', 'cjs', 'ts', 'mts', 'cts'].some((ext) => existsSync(`vite.config.${ext}`))
const config = own ? {} : { configFile: false, plugins: [winds()] }

if (cmd === 'dev') {
  const server = await createServer(config)
  await server.listen()
  server.printUrls()
  server.bindCLIShortcuts({ print: true })
} else if (cmd === 'build') {
  await build(config)
} else if (cmd === 'preview') {
  ;(await preview(config)).printUrls()
} else {
  console.error(`Unknown command "${cmd}". Use: winds dev | build | preview`)
  process.exit(1)
}
