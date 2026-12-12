// Run from the repository root after cargo build, with playwright-core on NODE_PATH
// and Chrome installed. Uses a temporary browser profile and a local test server.
const { chromium } = require("playwright-core");
const assert = require("node:assert/strict");
const { spawn } = require("node:child_process");
const base = "http://127.0.0.1:18089";

async function check(page) {
  page.setDefaultTimeout(10000);
  page.on("pageerror", e => { throw e; });
  const post = async action => {
    const response = await fetch(base + "/api/shot/" + action, { method: "POST" });
    assert.equal(response.status, 200);
  };
  await new Promise((resolve, reject) => {
    const req = require("node:http").request(base + "/api/v2/brewratio", { method: "POST" }, res => {
      res.resume();
      if (res.statusCode === 200) resolve();
      else reject(new Error("Recipe failed: " + res.statusCode));
    });
    req.on("error", reject);
    req.end(JSON.stringify({ SYNC_BEVERAGE_WEIGHT: 36 }));
  });
  await post("start");
  await page.goto(base);
  const time = page.locator("#f-time"), weight = page.locator("#f-weight");
  await time.waitFor();
  let requests = 0;
  page.on("request", r => { if (r.url().includes("/api/shot/result")) requests++; });
  for (const [seconds, grams, field] of [["1:05", "", "time"], ["28..5", "", "time"], ["28.5", "abc", "weight"]]) {
    await time.fill(seconds);
    await weight.fill(grams);
    await page.locator("#shot-form").evaluate(form => form.requestSubmit());
    assert.match(await page.innerText("#form-hint"), new RegExp(field));
    assert.equal(await time.inputValue(), seconds);
    assert.equal(await weight.inputValue(), grams);
    assert.ok(await page.isDisabled("#send"));
  }
  assert.equal(requests, 0);
  for (const colorScheme of ["light", "dark"]) {
    await page.emulateMedia({ colorScheme });
    await page.waitForFunction(mode => document.documentElement.dataset.theme === mode, colorScheme);
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), 390);
    await page.screenshot({ path: "target/" + colorScheme + ".png" });
  }
  for (const grams of ["36,5", ""]) {
    await time.fill("28.5");
    await weight.fill(grams);
    const pending = page.waitForRequest(r => r.url().includes("/api/shot/result?shot_id="));
    await page.click("#send");
    const request = await pending;
    assert.deepEqual(request.postDataJSON(), grams ? { time_s: 28.5, weight_g: 36.5 } : { time_s: 28.5 });
    assert.equal((await request.response()).status(), 200);
    await post("start");
    await page.waitForFunction(() => document.getElementById("f-time").value === "");
    assert.equal(await weight.inputValue(), grams);
  }
  await page.click("[data-abort]:visible");
  await post("abort");
  await post("start");
  await page.click(".s-danger:visible");
  await page.locator("#sheet-error").waitFor();
  assert.match(await page.innerText("#sheet-error"), /shot has ended/);
  await page.reload();
  await time.waitFor();
  await time.fill("30");
  await weight.fill("36");
  await page.route("**/api/shot/result?*", async route => {
    await post("abort");
    await post("start");
    await route.continue();
  });
  await page.click("#send");
  await page.getByText("That shot has ended.", { exact: true }).waitFor();
  await page.reload();
  await time.waitFor();
  for (const path of ["/api/state", "/api/events?"]) {
    await time.fill("29");
    await page.evaluate(path => {
      const original = window.fetch;
      window.fetch = async (url, opts) => {
        if (!url.startsWith(path)) return original(url, opts);
        window.fetch = original;
        window.stalled = path;
        return new Response(new ReadableStream({
          start(controller) {
            opts.signal.addEventListener("abort", () => {
              window.aborted = path;
              if (path === "/api/state") {
                const label = document.getElementById("sys-label");
                new MutationObserver(() => {
                  if (label.textContent === "Offline") window.sawOffline = true;
                }).observe(label, { childList: true });
              }
              controller.error(opts.signal.reason);
            });
          }
        }));
      };
    }, path);
    if (path === "/api/state") await page.waitForFunction(p => window.stalled === p, path);
    await post("abort");
    await post("start");
    await page.waitForFunction(p => window.aborted === p, path);
    await page.waitForFunction(() => document.getElementById("f-time").value === "");
    await time.waitFor();
    if (path === "/api/state") assert.ok(await page.evaluate(() => window.sawOffline));
  }
}

(async () => {
  const browser = await chromium.launch({ channel: "chrome" });
  const server = spawn("target/debug/gbs-anywhere" + (process.platform === "win32" ? ".exe" : ""),
    ["--bind", "127.0.0.1", "-p", "18089", "--control", "off", "--no-stdin", "--config", "target/browser/test.json", "--update-check", "off"]);
  try {
    const page = await browser.newPage({ viewport: { width: 390, height: 844 }, locale: "en-US" });
    await page.request.get(base + "/api/state", { maxRetries: 2 });
    assert.equal(server.exitCode, null);
    await check(page);
    console.log("Manual shots and polling passed");
  } finally {
    server.kill();
    await browser.close();
  }
})();
