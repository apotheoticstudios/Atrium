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
        // Vitest may run inside a private worker checkout under .team.
        // The development server must never serve these directories.
        ...(process.env.VITEST ? [] : ['**/.team/**']),
      ],
    },
  },
  build: {
    // The second one is the card over the window of a site.
    rollupOptions: { input: ['index.html', 'progress.html'] },
  },
  test: {
    include: ['ui/tests/**/*.test.{ts,tsx}'],
    environment: 'jsdom',
    // The page tests work on real files, which takes GitHub's Windows machines over 5 seconds.
    testTimeout: 30_000,
  },
})
