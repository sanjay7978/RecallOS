import assert from "node:assert/strict";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { chromium, type BrowserContext } from "playwright";
import manifest from "../.output/chrome-mv3/manifest.json" with { type: "json" };

test("production Chrome bundle limits permissions and reviews and discards synthetic exports", { timeout: 45_000 }, async () => {
  assert.equal(manifest.manifest_version, 3);
  assert.equal(manifest.incognito, "not_allowed");
  assert.deepEqual(manifest.permissions, ["storage"]);
  assert.deepEqual(manifest.optional_permissions, ["history"]);
  for (const field of ["host_permissions", "optional_host_permissions", "content_scripts", "externally_connectable"]) {
    assert.equal(Reflect.has(manifest, field), false);
  }

  const profile = await mkdtemp(join(tmpdir(), "recallos-export-test-"));
  const extension = fileURLToPath(new URL("../.output/chrome-mv3", import.meta.url));
  let context: BrowserContext | undefined;
  try {
    context = await chromium.launchPersistentContext(profile, {
      channel: "chromium", headless: true, acceptDownloads: true,
      args: [
        `--disable-extensions-except=${extension}`, `--load-extension=${extension}`,
        "--disable-sync", "--disable-background-networking", "--no-first-run",
      ],
    });
    context.setDefaultTimeout(8_000);
    let externalRequests = 0;
    await context.route(/^https?:/, route => {
      externalRequests += 1;
      return route.abort();
    });

    const worker = context.serviceWorkers()[0] ?? await context.waitForEvent("serviceworker");
    const origin = `chrome-extension://${new URL(worker.url()).hostname}`;
    assert.equal(await worker.evaluate(() => chrome.extension.isAllowedIncognitoAccess()), false);
    assert.equal(await worker.evaluate(() => chrome.permissions.contains({ permissions: ["history"] })), false);

    const page = await context.newPage();
    const errors: string[] = [];
    page.on("pageerror", error => errors.push(error.message));

    // Chrome owns the permission prompt. Replace only the page's history and
    // permission APIs for the synthetic interaction. The worker and its
    // actual Chrome permission/storage APIs are untouched.
    await page.addInitScript(() => {
      if (location.protocol !== "chrome-extension:") return;
      const state = { granted: false, reads: 0, allow: false, hang: false, removes: 0 };
      Object.defineProperty(globalThis, "recallosTest", { value: state });
      const history = {
        search: async () => {
          state.reads += 1;
          if (state.hang) return new Promise(() => {});
          return [{ url: "https://example.com/guides/test?dummy=token#junk", title: "Synthetic guide" }];
        },
        getVisits: async () => [
          { visitId: "1", visitTime: Date.UTC(2026, 5, 1, 12), isLocal: true },
          { visitId: "2", visitTime: Date.UTC(2026, 5, 1, 12), isLocal: false },
        ],
      };
      for (const api of new Set([chrome, globalThis.browser].filter(Boolean))) {
        api.permissions.request = async () => state.granted = state.allow;
        api.permissions.contains = async () => state.granted;
        api.permissions.remove = async () => {
          state.removes += 1;
          state.granted = false;
          return true;
        };
        Object.defineProperty(api, "history", { value: history });
      }
    });
    await page.goto(origin + "/export.html");
    await page.getByText("Choose the history you want to review.").waitFor();
    const limited = await context.newPage();
    await limited.goto(origin + "/export.html");
    await limited.getByText(/Close other exporter tabs/i).waitFor();
    await limited.close();
    await page.getByLabel("Start (local time)").fill("2026-05-31T00:00");
    await page.getByLabel("End, excluded (local time)").fill("2026-06-03T00:00");
    await page.getByLabel("Exact hosts").fill("example.com");
    const prepare = page.getByRole("button", { name: "Prepare preview" });
    await prepare.click();
    await page.getByText("History permission was denied. No history was exported.").waitFor();
    assert.equal(await page.evaluate(() => globalThis.recallosTest.reads), 0);

    await page.evaluate(() => { globalThis.recallosTest.allow = true; });
    await page.getByLabel("Include screened page titles").check();
    await prepare.click();
    try {
      await page.getByText("History permission released. Review the visits before downloading.").waitFor();
    } catch (error) {
      throw new Error(`Exporter status: ${await page.locator("#status").innerText()}; browser errors: ${errors.join(", ")}; fixture state: ${JSON.stringify(await page.evaluate(() => globalThis.recallosTest))}`, { cause: error });
    }
    assert.equal(await page.evaluate(() => globalThis.recallosTest.granted), false);
    assert.equal(await page.evaluate(() => globalThis.recallosTest.removes), 1);
    assert.match(await page.locator("#visits").innerText(), /Synthetic guide · https:\/\/example\.com\/guides\/test/);
    assert.doesNotMatch(await page.locator("#visits").innerText(), /dummy|junk/);
    const downloadPromise = page.waitForEvent("download");
    await page.getByRole("button", { name: "Download reviewed export" }).click();
    const download = await downloadPromise;
    const exported = JSON.parse(await readFile(await download.path(), "utf8"));
    assert.deepEqual(exported.visits, [{
      visitKey: "1", visitedAtMs: Date.UTC(2026, 5, 1, 12),
      safeUrl: "https://example.com/guides/test", title: "Synthetic guide",
    }]);

    await page.evaluate(() => { globalThis.recallosTest.hang = true; });
    await prepare.click();
    await page.getByRole("button", { name: "Cancel preparation" }).click();
    await page.getByText("Preparation canceled.").waitFor();
    assert.equal(await page.evaluate(() => globalThis.recallosTest.granted), false);
    assert.equal(await page.locator("#visits li").count(), 0);
    await prepare.click();
    await page.waitForFunction(() => globalThis.recallosTest.granted);
    await page.close();

    const reopened = await context.newPage();
    await reopened.goto(origin + "/export.html");
    await reopened.getByText("Choose the history you want to review.").waitFor();
    assert.equal(await reopened.locator("#visits li").count(), 0);
    assert.deepEqual(await worker.evaluate(async () => Object.keys(await chrome.storage.local.get(null))), ["sourceNamespace"]);
    assert.equal(await worker.evaluate(() => chrome.permissions.contains({ permissions: ["history"] })), false);
    assert.deepEqual(errors, []);
    assert.equal(externalRequests, 0);
  } finally {
    try {
      await context?.close();
    } finally {
      await rm(profile, { recursive: true, force: true });
    }
  }
});
