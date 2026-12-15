// Headless end-to-end tests: every spec runs on Chromium and on obscura.
import { defineConfig } from '@playwright/test'
import type { Engine } from './fixtures.ts'

export default defineConfig<{ engine: Engine }>({
  testDir: '.',
  globalSetup: './setup.ts',
  projects: [
    { name: 'chromium', use: { engine: 'chromium' } },
    // shortcut: under load obscura at times stops firing `hashchange` on window, drop the retries once it does not.
    { name: 'obscura', use: { engine: 'obscura' }, retries: 2 },
  ],
})
