import { defineConfig } from 'vite'
import { svelte } from '@sveltejs/vite-plugin-svelte'

// The dashboard talks to both services through the dev server so the browser
// never needs CORS on the API or a second origin in development.
export default defineConfig({
  plugins: [svelte()],
  server: {
    proxy: {
      '/v1': 'http://localhost:8080',
      '/artifacts': 'http://localhost:8090',
      '/auth': 'http://localhost:8080',
    },
  },
})
