// Headless end-to-end tests: every spec runs on Chromium and on obscura.
import { defineConfig } from '@playwright/test'
import type { Engine } from './fixtures.ts'

export default defineConfig<{ engine: Engine }>({
  testDir: '.',
  globalSetup: './setup.ts',
  projects: [
    { name: 'chromium', use: { engine: 'chromium' } },
    { name: 'obscura', use: { engine: 'obscura' } },
  ],
})
