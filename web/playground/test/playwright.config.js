// Open the built playground in a headless browser.
//
//   bash scripts/build_playground.sh playground
//   cd web/playground/test && npm install && npx playwright test
//
// PLAYGROUND_DIR names the built playground when it is somewhere other
// than `playground` at the repository's root. PLAYWRIGHT_CHANNEL names an
// installed browser to use (`msedge`, `chrome`) in place of the one
// Playwright downloads.
import path from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig } from "@playwright/test";

const repository = fileURLToPath(new URL("../../..", import.meta.url));
const built = path.resolve(process.env.PLAYGROUND_DIR ?? path.join(repository, "playground"));

export default defineConfig({
  testDir: ".",
  timeout: 60_000,
  reporter: [["list"]],
  use: {
    baseURL: "http://127.0.0.1:8766",
    headless: true,
    channel: process.env.PLAYWRIGHT_CHANNEL || undefined,
    viewport: { width: 1280, height: 800 },
  },
  webServer: {
    command: `node "${path.join(repository, "scripts", "serve_static_files.mjs")}"`,
    env: { ROOT: built, PORT: "8766" },
    url: "http://127.0.0.1:8766/",
    reuseExistingServer: false,
    stdout: "pipe",
    stderr: "pipe",
    timeout: 30_000,
  },
});
