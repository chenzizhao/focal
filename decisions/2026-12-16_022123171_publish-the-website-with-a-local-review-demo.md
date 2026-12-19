+++
schema_version = 1
id = "01M9YAF1B34PQCGHCWEA68M18D"
title = "Publish the website with a local review demo"
date = "2026-12-16"
status = "accepted"
tags = ["website", "deployment", "privacy"]
supersedes = []
superseded_by = []
depends_on = []
related_to = []
+++
## Decision

Publish Focal's website at [focal.nheer.io](https://focal.nheer.io/) from this repository. A Cloudflare Worker serves the static page and its [interactive review demo](https://focal.nheer.io/#demo). The demo runs entirely in the browser.

The page may count seven fixed actions as daily totals through a private service binding. It never sends text a visitor selects, types or copies, or anything that identifies them.

## Context

Reviewing a file an agent wrote is Focal's main use, and it is hard to explain without trying it. A download is a lot to ask for that, and the app runs only on macOS and Linux.

The demo is a small rewrite in JavaScript of the word comparison, the note anchoring and the "Copy for Agent" prompt. Compiling `focal-core` to WebAssembly would share the code, but it would add a build step and a large download for one short sample text.

The setup follows zdeck's website. A Python script builds the page from plain files. Only `/_events/*` runs the Worker code. Generating the production configuration at deploy time keeps the counter Worker's name out of Git.

## Consequences

- The demo can drift from the app. Changes to `diff.rs`, `review.rs` or the palette in `theme.rs` need the same change in `site/`.
- The app itself still has no analytics. The README and the page say what the website counts.
- A blocked request or a counter outage leaves the demo and the install instructions working.
- Publishing is a manual step after a release, described in the [site guide](../site/README.md).
