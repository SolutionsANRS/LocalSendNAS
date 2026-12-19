import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

// In development the backend runs on http://localhost:53380 (scripts/dev.*).
const backend = process.env.LSN_BACKEND ?? 'http://127.0.0.1:53380'

export default defineConfig({
  plugins: [react()],
  build: { outDir: 'dist', emptyOutDir: true, sourcemap: false, chunkSizeWarningLimit: 800 },
  server: { port: 5173, proxy: { '/api': { target: backend, changeOrigin: false }, '/pkgsrc': backend } },
  preview: { port: 4173, proxy: { '/api': { target: backend, changeOrigin: false } } },
})
