import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: './flows',
  timeout: 30_000,
  fullyParallel: false,
  workers: 1,
  globalSetup: require.resolve('./global-setup'),
  reporter: 'list',
});
