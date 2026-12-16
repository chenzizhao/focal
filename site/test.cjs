// Run after 'mise run site'. Pass --live to check the deployed site, or
// --shots DIR to save screenshots of the local one.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { chromium } = require("playwright");

const origin = "https://focal.nheer.io";
const root = path.join(__dirname, "../target/site");
const live = process.argv.includes("--live");
const shots = process.argv.includes("--shots")
  ? process.argv[process.argv.indexOf("--shots") + 1]
  : null;
const types = {
  ".html": "text/html",
  ".css": "text/css",
  ".js": "text/javascript",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".webp": "image/webp",
  ".ttf": "font/ttf",
};
const prompt = (quote, note) =>
  "Please revise release-plan.md according to these review notes. The notes are also saved in release-plan.review.md; delete each note there once it is handled.\n\n" +
  `1. Line 3: "${quote}"\n   ${note}\n`;

async function open(browser, options = {}) {
  const context = await browser.newContext({
    reducedMotion: "reduce",
    permissions: ["clipboard-read", "clipboard-write"],
    ...options,
  });
  const page = await context.newPage();
  page.errors = [];
  page.on("pageerror", (e) => page.errors.push(e.message));
  page.on("console", (m) => {
    if (m.type() === "error") page.errors.push(m.text());
  });
  page.on("request", (r) => {
    const url = new URL(r.url());
    assert.equal(url.origin, origin);
    assert.ok(!url.pathname.startsWith("/_events/"), "Browser tests must never send live counts");
  });
  if (!live) {
    const policy = fs
      .readFileSync(path.join(root, "_headers"), "utf8")
      .match(/Content-Security-Policy: (.*)/)[1];
    await page.route(origin + "/**", (route) => {
      const name = new URL(route.request().url()).pathname;
      const file = path.join(root, name === "/" ? "index.html" : name);
      return route.fulfill({
        body: fs.readFileSync(file),
        headers: {
          "content-type": types[path.extname(file)],
          "content-security-policy": policy,
        },
      });
    });
  }
  return page;
}

// Drag across a run of words the way a reader would.
async function select(page, words) {
  const [x1, y1, x2, y2] = await page.evaluate((words) => {
    const doc = document.getElementById("doc");
    const at = doc.textContent.indexOf(words);
    const range = document.createRange();
    const walker = document.createTreeWalker(doc, NodeFilter.SHOW_TEXT);
    let left = at,
      started = false;
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      if (!started && left < node.length) {
        range.setStart(node, left);
        started = true;
        left += words.length;
      }
      if (started && left <= node.length) {
        range.setEnd(node, left);
        break;
      }
      left -= node.length;
    }
    doc.scrollIntoView({ block: "center" });
    const rects = range.getClientRects();
    const [a, b] = [rects[0], rects[rects.length - 1]];
    return [a.left, (a.top + a.bottom) / 2, b.right, (b.top + b.bottom) / 2];
  }, words);
  await page.mouse.move(x1 + 1, y1);
  await page.mouse.down();
  await page.mouse.move(x2 - 1, y2, { steps: 6 });
  await page.mouse.up();
  await page.locator("#add").waitFor();
}

const shot = async (page, name, options) =>
  shots && page.screenshot({ path: path.join(shots, name + ".png"), ...options });
const toDemo = (page) =>
  page.evaluate(() => document.getElementById("demo").scrollIntoView());

async function review(browser, name, options) {
  const page = await open(browser, options);
  const response = await page.goto(origin + "/");
  assert.equal(response.status(), 200);
  await page.evaluate(() => document.fonts.ready);
  if (live) {
    assert.match(response.headers()["content-security-policy"], /object-src 'none'/);
  }
  await shot(page, name + "-1-top");
  await toDemo(page);

  // The hidden syntax keeps page positions equal to file positions.
  const source = () => page.evaluate(() => document.getElementById("doc").textContent);
  const before = await source();
  assert.match(before, /^# Release plan\n\nWe ship version 2\.0 on \*\*Friday\*\*\./);

  // The agent's edit.
  await page.click("#run");
  assert.equal(await page.innerText("#count"), "3 changes");
  assert.deepEqual(await page.locator(".new").allTextContents(), [
    "three",
    "for an hour",
    "roll back",
    "a copy of production",
    "- [ ] Tell support before the first stage".slice(6),
  ]);
  assert.deepEqual(
    await page.locator(".gone").evaluateAll((all) => all.map((e) => e.dataset.was)),
    ["stop", "staging"],
  );
  await page.click("#next");
  assert.equal(
    await page.innerText("#hint"),
    "Change 1 of 3. Added “three”, “for an hour”, “roll back”. Deleted “stop”.",
  );
  await page.click("#previous");
  assert.match(await page.innerText("#hint"), /^Change 3 of 3\. Added “Tell support/);
  await shot(page, name + "-2-changes");

  // Markdown syntax shows around the caret; typing changes nothing.
  const after = await source();
  await page.locator("#doc strong").click();
  await page.locator("#doc strong .syntax").first().waitFor();
  await page.keyboard.type("x");
  await page.keyboard.press("Backspace");
  assert.equal(await source(), after);

  // A note on a selection.
  await select(page, "for an hour after each one");
  await page.click("#add");
  await shot(page, name + "-3-card");
  await page.fill("#note", "Make it 30 minutes.");
  await page.press("#note", "Enter");
  assert.equal(await page.innerText("#notes-title"), "Notes 1");
  assert.equal(await page.locator(".noted").first().isVisible(), true);

  // Cancelling keeps nothing.
  await page.click("#line-note");
  await page.fill("#note", "Never mind");
  await page.press("#note", "Escape");
  assert.equal(await page.locator("#list li").count(), 1);

  await page.click("#copy");
  await page.getByText("Copied. Paste it").waitFor();
  const copied = prompt("for an hour after each one", "Make it 30 minutes.");
  assert.equal(await page.evaluate(() => navigator.clipboard.readText()), copied);
  assert.equal(await page.locator("#prompt").textContent(), copied);
  assert.equal(await page.locator(".steps .done").count(), 3);
  await toDemo(page);
  await shot(page, name + "-4-copied");
  if (shots) {
    for (const image of await page.locator("img").all()) await image.scrollIntoViewIfNeeded();
    await page.waitForTimeout(300);
    await shot(page, name + "-5-page", { fullPage: true });
  }

  // Editing and deleting notes, dismissing changes, starting over.
  await page.getByRole("button", { name: /^Edit note/ }).click();
  assert.equal(await page.inputValue("#note"), "Make it 30 minutes.");
  await page.fill("#note", "Make it <b>30</b> minutes.");
  await page.click("#save");
  assert.equal(await page.locator("#list li p").innerText(), "Make it <b>30</b> minutes.");
  assert.equal(await page.locator("#handoff").isHidden(), true);
  await page.click("#dismiss");
  assert.equal(await page.locator(".new").count(), 0);
  assert.equal(await source(), after);
  await page.getByRole("button", { name: /^Delete note/ }).click();
  assert.equal(await page.locator("#list li").count(), 0);
  await page.click("#reset");
  assert.equal(await source(), before);

  // A note on a passage the agent then rewrites stays in the list.
  await select(page, "we stop");
  await page.click("#add");
  await page.fill("#note", "Say how.");
  await page.press("#note", "Enter");
  await page.click("#run");
  await page.getByText("passage changed").waitFor();

  for (const button of await page.locator("[data-copy]").all()) {
    await button.click();
    const command = await button.locator("xpath=preceding-sibling::pre").textContent();
    assert.equal(await page.evaluate(() => navigator.clipboard.readText()), command);
  }
  assert.deepEqual(page.errors, []);
  await page.context().close();
}

// The whole review with the keyboard alone.
async function keyboard(browser) {
  const page = await open(browser);
  await page.goto(origin + "/#demo");
  await page.focus("#run");
  await page.keyboard.press("Enter");
  assert.equal(await page.evaluate(() => document.activeElement.id), "count");
  await page.focus("#doc");
  await page.keyboard.press("Control+Alt+ArrowDown");
  assert.match(await page.innerText("#hint"), /^Change 1 of 3/);
  await page.locator("#doc .task").nth(1).click();
  for (let n = 0; n < 3; n++) await page.keyboard.press("Shift+ArrowRight");
  const chosen = await page.evaluate(() => getSelection().toString());
  assert.equal(chosen.length, 3);
  await page.keyboard.press("Control+Alt+KeyM");
  await page.keyboard.type("Walk");
  await page.keyboard.press("Enter");
  assert.equal(await page.locator("#list q").innerText(), chosen.trim());
  assert.equal(await page.evaluate(() => document.activeElement.id), "doc");
  // Without a selection the note is about the line.
  await page.click("#line-note");
  await page.keyboard.type("Which copy?");
  await page.keyboard.press("Enter");
  assert.equal(
    await page.locator("#list q").nth(1).innerText(),
    "Run the migration on a copy of production",
  );
  assert.deepEqual(page.errors, []);
  await page.context().close();
}

async function layout(browser) {
  const page = await open(browser);
  await page.goto(origin + "/#demo");
  await page.click("#run");
  await page.click("#line-note");
  await page.fill("#note", "word ".repeat(40) + "x".repeat(80));
  await page.click("#save");
  await page.click("#copy");
  for (const width of [320, 390, 640, 768, 960, 1024, 1440, 1920]) {
    await page.setViewportSize({ width, height: 900 });
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), width);
    assert.deepEqual(
      await page.evaluate(() =>
        [...document.querySelectorAll("h1,h2:not(.sr),.line,.chart,.notes,.window,.steps,table,.command,.button,.pitch")]
          .filter((e) => e.scrollWidth > e.clientWidth + 1)
          .map((e) => e.className || e.textContent),
      ),
      [],
      "Nothing is cut off at " + width,
    );
  }
  assert.equal(
    await page.locator("link[rel=canonical]").getAttribute("href"),
    origin + "/",
  );
  assert.equal(
    await page.locator('a[href*="/releases/tag/"]').getAttribute("href"),
    fs
      .readFileSync(path.join(root, "index.html"), "utf8")
      .match(/https:\/\/github\.com\/niklas-heer\/focal\/releases\/tag\/v[\d.]+/)[0],
  );
  await page.context().close();
}

async function accessibility(browser) {
  const axe = fs.readFileSync(require.resolve("axe-core/axe.min.js"), "utf8");
  for (const colorScheme of ["light", "dark"]) {
    const page = await open(browser, { colorScheme });
    await page.goto(origin + "/");
    await page.click("#run");
    await page.click("#line-note");
    await page.fill("#note", "Shorter, please.");
    await page.evaluate(axe);
    const check = async () =>
      (await page.evaluate(() => window.axe.run())).violations.flatMap((v) =>
        v.nodes.map((n) => `${colorScheme} ${v.id}: ${n.target} ${n.failureSummary}`),
      );
    assert.deepEqual(await check(), []);
    await page.click("#save");
    await page.click("#copy");
    await page.getByText("Copied. Paste it").waitFor();
    assert.deepEqual(await check(), []);
    await page.context().close();
  }
}

// Emulate a visible visit offline. Every request fails, so this also checks
// the demo during a counter outage and exactly what would leave the page.
async function counters(browser) {
  for (const mode of ["normal", "dnt", "gpc", "automated", "no-clipboard"]) {
    const page = await open(browser);
    await page.addInitScript((mode) => {
      Object.defineProperties(navigator, {
        webdriver: { value: mode === "automated" },
        doNotTrack: { value: mode === "dnt" ? "1" : null },
        globalPrivacyControl: { value: mode === "gpc" },
      });
      if (mode === "no-clipboard")
        navigator.clipboard.writeText = async () => {
          throw Error("blocked");
        };
      window.events = [];
      window.fetch = async (path, init) => {
        window.events.push([path, init]);
        throw Error("offline");
      };
      document.addEventListener("click", (e) => {
        if (e.target.closest('a[href^="https:"]')) e.preventDefault();
      });
    }, mode);
    await page.goto(origin + "/");
    // Cancelled and empty notes are not counted.
    await page.click("#line-note");
    await page.fill("#note", "private text");
    await page.click("#cancel");
    await page.click("#line-note");
    await page.press("#note", "Enter");
    assert.deepEqual(
      await page.evaluate(() => window.events.map(([path]) => path)),
      ["normal", "no-clipboard"].includes(mode) ? ["/_events/view"] : [],
    );
    for (let n = 0; n < 2; n++) {
      await page.click("#run");
      await page.click("#line-note");
      await page.fill("#note", "private text");
      await page.press("#note", "Enter");
      await page.click("#copy");
      await page.getByText(mode === "no-clipboard" ? "is selected" : "Copied. Paste it").waitFor();
      if (mode === "no-clipboard")
        assert.match(
          await page.evaluate(() => getSelection().toString()),
          /^Please revise[^]*private text/,
        );
      await page.click("#reset");
    }
    for (const kind of ["download", "github", "video"])
      for (const link of await page.locator(`[data-count="${kind}"]`).all()) await link.click();
    const calls = await page.evaluate(() => window.events);
    const expected = [
      "view",
      "changes",
      "add-note",
      "copy-feedback",
      "download",
      "github",
      "video",
    ].filter((name) => mode !== "no-clipboard" || name !== "copy-feedback");
    assert.deepEqual(
      calls.map(([path]) => path),
      ["normal", "no-clipboard"].includes(mode) ? expected.map((name) => "/_events/" + name) : [],
    );
    for (const [, init] of calls)
      assert.deepEqual(init, {
        method: "POST",
        headers: { "X-Site-Event": "1" },
        credentials: "omit",
        referrerPolicy: "no-referrer",
        redirect: "error",
        keepalive: true,
      });
    await page.context().close();
  }
}

(async () => {
  if (shots) fs.mkdirSync(shots, { recursive: true });
  const browser = await chromium.launch();
  try {
    await review(browser, "desktop", { viewport: { width: 1440, height: 900 } });
    await review(browser, "dark", { viewport: { width: 1440, height: 900 }, colorScheme: "dark" });
    await review(browser, "mobile", { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });
    await keyboard(browser);
    await layout(browser);
    await accessibility(browser);
    // Only the local tests emulate visitors with counting enabled.
    if (!live) {
      await counters(browser);
    } else {
      const page = await open(browser);
      assert.equal((await page.request.get(origin + "/missing-check/")).status(), 404);
    }
    console.log("Review, keyboard, layout and accessibility passed", live ? origin : "locally");
    console.log(live ? "Live 404 passed. No counts sent." : "Counter checks passed.");
  } finally {
    await browser.close();
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
