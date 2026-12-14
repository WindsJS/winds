import { defineConfig } from 'vite'
import winds from 'windsjs/vite'

// js-framework-benchmark serves index.html from this folder and expects the app at dist/main.js.
export default defineConfig({
  plugins: [winds()],
  build: { rolldownOptions: { input: 'src/main.js', output: { entryFileNames: 'main.js' } } },
})
