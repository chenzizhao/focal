# focal.nheer.io

The website is a static page with a small [review demo](https://focal.nheer.io/#demo) that runs in the browser. A Cloudflare Worker named `focal` serves it. The [decision record](../decisions/2026-12-16_022123171_publish-the-website-with-a-local-review-demo.md) explains why.

## Build and test

Run `mise run site` from the repository root with Python 3.11 or newer. The build writes `target/site`. It reads the version from `crates/focal/Cargo.toml` and copies the typefaces and pictures from `assets/fonts` and `docs/images`, so there is one copy of each in Git.

The browser checks need Node.js, Playwright and axe-core. Install them once, then run both tests:

```sh
npm install --prefix site --no-save --package-lock=false playwright@1.63.0 axe-core@4.10.3
site/node_modules/.bin/playwright install chromium
node --test site/worker.test.mjs
node site/test.cjs
```

`test.cjs` hands the built files straight to Chromium, with the same content security policy as the live site. It walks through the demo on a desktop, on a phone-sized screen and with the keyboard alone. It also checks eight widths, both color schemes with axe, the copied commands and exactly which requests a visit would send. Add `--shots DIR` to save screenshots.

## The demo

The sample is the `release-plan.md` from Focal's video, before and after the agent's edit. `public/demo.js` compares the two texts in the browser, lines first and then words, like `crates/focal-core/src/diff.rs`. Note positions and the copied prompt follow `crates/focal-core/src/review.rs`. When one of those changes, update the demo too.

Notes live in the page's memory. Closing or reloading the tab removes them.

## Daily totals

The page can report seven fixed actions, each at most once per page load:

| Action | Counted when |
| --- | --- |
| `view` | the page is visible |
| `changes` | the agent's edit is shown |
| `add-note` | a note with text is saved |
| `copy-feedback` | the prompt reached the clipboard |
| `download` | a release link is clicked |
| `github` | another link to the repository is clicked |
| `video` | the YouTube link is clicked |

A request carries the action's name in its path and no body. Notes, selections, copied text, cookies and visitor IDs are never sent. The page sends nothing for automated browsers, local previews, Do Not Track or Global Privacy Control.

Only `/_events/*` runs the Worker. It checks the request again and passes the name through a private service binding to the `FocalMetrics` entrypoint, which adds one to that day's total. Everything on the page works when counting fails.

## Publish

1. Deploy the private counter Worker with its `FocalMetrics` entrypoint first.
2. Check that the GitHub release for the version in `crates/focal/Cargo.toml` exists, because the page links to it.
3. Sign in to Cloudflare with Wrangler, set `COUNTER_SERVICE` to the counter Worker's name and run `mise run deploy-site`. This builds the site, writes the production configuration to `site/.wrangler/production.json` (ignored by Git) and deploys it with Wrangler 4.171.0.
4. Run `node site/test.cjs --live`. It sends no counts.

To undo a deployment, pick the last good version under **Deployments** of the `focal` Worker in Cloudflare and roll back.

## Assets

The iA Writer typefaces are served unmodified, with [their license](../assets/fonts/LICENSE.md) beside them. `public/social.png` is a 1200 × 630 screenshot of the page after the agent's edit, with the menu and steps hidden. Take a new one when the headline or the demo changes.
