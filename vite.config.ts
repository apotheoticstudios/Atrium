import { defineConfig } from 'vitest/config'

export default defineConfig({
  server: {
    watch: {
      ignored: ['**/.team/**', '**/.local/**', '**/target/**', '**/src-tauri/**', '**/crates/**'],
    },
    fs: {
      deny: [
        '.env',
        '.env.*',
        '*.{crt,pem}',
        '**/.git/**',
        '**/docs/team/accounts.local.json',
        '**/.local/**',
        '**/.team/**',
      ],
    },
  },
  test: {
    include: ['ui/tests/**/*.test.{ts,tsx}'],
    environment: 'jsdom',
  },
})
