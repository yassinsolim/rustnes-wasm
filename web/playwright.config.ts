import { defineConfig, devices } from "@playwright/test";

// Set BASE_URL to test a deployed site instead of the local build.
const live = process.env.BASE_URL;

export default defineConfig({
  testDir: "e2e",
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  workers: 2,
  reporter: "list",
  use: {
    ...devices["Desktop Chrome"],
    viewport: { width: 1440, height: 1000 },
    baseURL: live ?? "http://localhost:4327/",
    trace: "retain-on-failure",
  },
  webServer: live
    ? undefined
    : { command: "npx vite preview --port 4327 --strictPort", url: "http://localhost:4327/" },
});
