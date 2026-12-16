// A small review in the browser. Notes, selections and copied text stay here.
// Only fixed action names are counted, each at most once per page.
const counted = new Set();
async function countAction(action) {
  if (
    location.origin !== "https://focal.nheer.io" ||
    navigator.webdriver ||
    navigator.globalPrivacyControl ||
    navigator.doNotTrack === "1" ||
    counted.has(action)
  )
    return;
  counted.add(action);
  try {
    await fetch("/_events/" + action, {
      method: "POST",
      headers: { "X-Site-Event": "1" },
      credentials: "omit",
      referrerPolicy: "no-referrer",
      redirect: "error",
      keepalive: true,
    });
  } catch {
    // Everything works offline.
  }
}

function visiblePage() {
  if (document.visibilityState !== "visible") return;
  countAction("view");
  document.removeEventListener("visibilitychange", visiblePage);
}
document.addEventListener("visibilitychange", visiblePage);
visiblePage();
for (const link of document.querySelectorAll("a[data-count]"))
  link.addEventListener("click", () => countAction(link.dataset.count));

// The document from Focal's video, before and after the agent's edit.
const FILE = "release-plan.md";
const SIDECAR = "release-plan.review.md";
const CHART = `
\`\`\`mermaid
flowchart LR
    Freeze --> Staging --> Release
\`\`\`
`;
const BEFORE =
  `# Release plan

We ship version 2.0 on **Friday**. The update goes out in stages, and we watch the error rate after each one. If a stage fails, we stop.

- [x] Freeze the release branch
- [ ] Run the migration on staging
- [ ] Write the rollback steps
` + CHART;
const AFTER =
  `# Release plan

We ship version 2.0 on **Friday**. The update goes out in three stages, and we watch the error rate for an hour after each one. If a stage fails, we roll back.

- [x] Freeze the release branch
- [ ] Run the migration on a copy of production
- [ ] Write the rollback steps
- [ ] Tell support before the first stage
` + CHART;

const el = (id) => document.getElementById(id);
const doc = el("doc");
const none = () => ({ inserted: [], deleted: [], hunks: [] });
let text, changes, notes, current, caret, draft, selected, done;

// --- Differences: lines first, then words, as in focal-core's diff.rs. ---

function align(a, b) {
  const table = Array.from({ length: a.length + 1 }, () =>
    new Array(b.length + 1).fill(0),
  );
  for (let i = a.length - 1; i >= 0; i--)
    for (let j = b.length - 1; j >= 0; j--)
      table[i][j] =
        a[i] === b[j]
          ? table[i + 1][j + 1] + 1
          : Math.max(table[i + 1][j], table[i][j + 1]);
  const steps = [];
  let i = 0,
    j = 0;
  while (i < a.length || j < b.length) {
    if (i < a.length && j < b.length && a[i] === b[j]) {
      steps.push(["same", a[i++]]);
      j++;
    } else if (i < a.length && (j === b.length || table[i + 1][j] >= table[i][j + 1]))
      steps.push(["deleted", a[i++]]);
    else steps.push(["inserted", b[j++]]);
  }
  return steps;
}

function compare(before, after) {
  const out = none();
  const lines = (s) => s.match(/[^\n]*\n/g) ?? [];
  const words = (s) => s.match(/[\p{L}\p{N}_]+|\s+|./gu) ?? [];
  let at = 0,
    removed = "",
    added = "";
  const flush = () => {
    if (!removed && !added) return;
    const start = at;
    if (removed.trim() || added.trim()) out.hunks.push([start, start + added.length]);
    for (const [kind, word] of align(words(removed), words(added))) {
      const last = out[kind]?.at(-1);
      if (kind === "deleted") {
        if (last?.[0] === at) last[1] += word;
        else if (word.trim()) out.deleted.push([at, word]);
        continue;
      }
      if (kind === "inserted") {
        if (last?.[1] === at) last[1] += word.length;
        else out.inserted.push([at, at + word.length]);
      }
      at += word.length;
    }
    removed = added = "";
  };
  for (const [kind, line] of align(lines(before), lines(after))) {
    if (kind === "deleted") removed += line;
    else if (kind === "inserted") added += line;
    else {
      flush();
      at += line.length;
    }
  }
  flush();
  // Never tint the spaces at the ends of a change.
  out.inserted = out.inserted
    .map(([from, to]) => {
      const part = after.slice(from, to);
      return [from + part.length - part.trimStart().length, from + part.trimEnd().length];
    })
    .filter(([from, to]) => from < to);
  return out;
}

// --- Notes: the same anchoring and prompt as focal-core's review.rs. ---

const lineAt = (offset) => text.slice(0, offset).split("\n").length;
function anchor(note) {
  let best = null;
  for (let at = text.indexOf(note.quote); at >= 0; at = text.indexOf(note.quote, at + 1)) {
    const distance = Math.abs(lineAt(at) - note.line);
    if (!best || distance < best.distance)
      best = { distance, range: [at, at + note.quote.length] };
  }
  return best?.range;
}
function agentPrompt() {
  let out = `Please revise ${FILE} according to these review notes. The notes are also saved in ${SIDECAR}; delete each note there once it is handled.\n\n`;
  notes.forEach((note, n) => {
    out += `${n + 1}. Line ${note.line}: "${note.quote.replaceAll("\n", " ")}"\n`;
    for (const line of note.text.split("\n")) out += `   ${line}\n`;
  });
  return out;
}

// --- Drawing. The document's text content always equals the Markdown, with
// hidden syntax, so a position on the page is a position in the file. ---

const make = (tag, className, content) => {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (content !== undefined) node.textContent = content;
  return node;
};
const inside = ([from, to], a, b) => from < b && to > a;

function draw() {
  const noted = notes.map(anchor).filter(Boolean);
  const hunk = current === null ? null : changes.hunks[current];
  const layers = [
    ["new", changes.inserted],
    ["noted", noted],
    ["pending", draft?.range ? [draft.range] : []],
  ];
  const leaf = (parent, a, b) => {
    const cuts = new Set([a, b]);
    for (const [, ranges] of layers)
      for (const range of ranges)
        for (const at of range) if (at > a && at < b) cuts.add(at);
    for (const [at] of changes.deleted) if (at > a && at < b) cuts.add(at);
    const points = [...cuts].sort((x, y) => x - y);
    for (let n = 0; n < points.length - 1; n++) {
      const [from, to] = [points[n], points[n + 1]];
      for (const [at, was] of changes.deleted)
        if (at === from) {
          const mark = make("span", "gone");
          mark.dataset.was = was.trim();
          parent.append(mark);
        }
      const names = layers.filter(([, r]) => r.some((range) => inside(range, from, to)));
      parent.append(make("span", names.map(([name]) => name).join(" "), text.slice(from, to)));
    }
  };
  const syntax = (parent, a, b) => parent.append(make("span", "syntax", text.slice(a, b)));

  const nodes = [];
  let at = 0,
    fence = null;
  for (const line of text.split("\n").slice(0, -1)) {
    const start = at;
    const end = at + line.length;
    at = end + 1;
    if (line.startsWith("```")) {
      if (fence) {
        fence.append(line + "\n");
        fence = null;
        continue;
      }
      const chart = make("div", "chart");
      chart.contentEditable = "false";
      fence = make("span", "source");
      for (const label of ["Freeze", "Staging", "Release"]) {
        const box = make("i");
        box.dataset.label = label;
        chart.append(box);
      }
      chart.prepend(fence);
      nodes.push(chart);
    }
    if (fence) {
      fence.append(line + "\n");
      continue;
    }
    const row = make("div", "line");
    const [, mark, head, task] = line.match(/^((# )|- \[([ x])\] )?/);
    if (head) row.classList.add("heading", "opens");
    if (task) row.classList.add("task", task === "x" ? "checked" : "open-task");
    if (!line) row.classList.add("blank");
    if (changes.hunks.some((range) => inside(range, start, at))) row.classList.add("changed");
    if (hunk && inside(hunk, start, at)) row.classList.add("current");
    if (noted.some((range) => inside(range, start, at))) row.classList.add("has-note");
    let from = start;
    if (mark) {
      syntax(row, start, start + mark.length);
      from += mark.length;
    }
    for (const bold of line.matchAll(/\*\*(.+?)\*\*/g)) {
      const open = start + bold.index;
      const close = open + bold[0].length;
      leaf(row, from, open);
      const strong = make("strong", "opens");
      syntax(strong, open, open + 2);
      leaf(strong, open + 2, close - 2);
      syntax(strong, close - 2, close);
      row.append(strong);
      from = close;
    }
    if (from < end) leaf(row, from, end);
    row.append("\n");
    nodes.push(row);
  }
  doc.replaceChildren(...nodes);

  el("pill").hidden = !changes.hunks.length;
  el("count").textContent =
    changes.hunks.length + (changes.hunks.length === 1 ? " change" : " changes");
  drawNotes();
  for (const item of el("steps").children) {
    const complete = done.has(item.dataset.step);
    item.classList.toggle("done", complete);
    if (complete) item.setAttribute("aria-label", item.textContent.trim() + ", done");
    else item.removeAttribute("aria-label");
  }
  el("run").disabled = text === AFTER;
  el("reset").hidden = text === BEFORE && !notes.length;
}

function drawNotes() {
  el("notes-title").textContent = notes.length ? `Notes ${notes.length}` : "Notes";
  el("empty").hidden = notes.length > 0;
  el("copy").hidden = !notes.length;
  el("list").replaceChildren(
    ...notes.map((note) => {
      const item = make("li");
      const top = make("div");
      top.append(make("span", "", `Line ${note.line}`));
      if (!anchor(note)) top.append(make("b", "", "passage changed"));
      for (const [label, action] of [
        ["Edit", () => openCard(anchor(note) ?? null, note)],
        ["Delete", () => removeNote(note)],
      ]) {
        const button = make("button", "", label);
        button.type = "button";
        button.setAttribute("aria-label", `${label} note on line ${note.line}: ${note.text}`);
        button.addEventListener("click", action);
        top.append(button);
      }
      item.append(top, make("q", "", note.quote.replaceAll("\n", " ")), make("p", "", note.text));
      return item;
    }),
  );
}

// Copied notes are out of date as soon as a note changes.
function notesChanged() {
  el("handoff").hidden = true;
  el("copy").textContent = "Copy for Agent";
  done.delete("copy");
}
function removeNote(note) {
  notes = notes.filter((other) => other !== note);
  notesChanged();
  closeCard();
  say("Note deleted.");
  el("line-note").focus({ preventScroll: true });
}
const say = (message) => (el("hint").textContent = message);

// --- The caret and the selection. ---

function position(node, offset) {
  const range = document.createRange();
  range.setStart(doc, 0);
  range.setEnd(node, offset);
  return range.toString().length;
}
function placeCaret(offset) {
  const walker = document.createTreeWalker(doc, NodeFilter.SHOW_TEXT);
  let left = offset;
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    if (left <= node.length && !node.parentElement.matches(".syntax, .source")) {
      getSelection().collapse(node, left);
      return;
    }
    left -= node.length;
  }
}
function selection() {
  const now = getSelection();
  if (!now.rangeCount) return null;
  const range = now.getRangeAt(0);
  if (!doc.contains(range.startContainer) || !doc.contains(range.endContainer)) return null;
  return {
    range,
    from: position(range.startContainer, range.startOffset),
    to: position(range.endContainer, range.endOffset),
  };
}

let dragging = false,
  holding = false,
  timer;
function settle() {
  if (dragging || holding || draft) return;
  const now = selection();
  const add = el("add");
  selected = null;
  add.hidden = true;
  if (!now) return;
  caret = now.to;
  // Markdown syntax shows where the caret is and hides again elsewhere.
  if (now.from === now.to) {
    const at = getSelection().anchorNode;
    const open = (at.nodeType === 1 ? at : at.parentElement).closest(".opens");
    for (const node of doc.querySelectorAll(".opens"))
      node.classList.toggle("open", node === open);
    return;
  }
  const part = text.slice(now.from, now.to);
  if (!part.trim()) return;
  const from = now.from + part.length - part.trimStart().length;
  selected = [from, from + part.trim().length];
  add.hidden = false;
  place(add, [...now.range.getClientRects()].at(-1));
}
function place(node, rect) {
  const page = el("page").getBoundingClientRect();
  const left = Math.min(rect.left - page.left, page.width - node.offsetWidth - 12);
  node.style.left = Math.max(12, left) + "px";
  node.style.top = rect.bottom - page.top + 8 + "px";
}
document.addEventListener("selectionchange", () => {
  clearTimeout(timer);
  timer = setTimeout(settle, 80);
});
doc.addEventListener("pointerdown", (event) => (dragging = event.pointerType === "mouse"));
for (const name of ["pointerup", "pointercancel"])
  document.addEventListener(name, () => {
    dragging = false;
    setTimeout(settle);
  });
// The sample is for reading: keep the caret and selection, refuse edits.
for (const name of ["beforeinput", "drop", "dragstart", "paste", "cut"])
  doc.addEventListener(name, (event) => event.preventDefault());
doc.addEventListener("keydown", (event) => {
  if (!event.altKey || !(event.metaKey || event.ctrlKey)) return;
  if (event.code === "KeyM") addNote();
  else if (event.key === "ArrowDown") step(1);
  else if (event.key === "ArrowUp") step(-1);
  else return;
  event.preventDefault();
});

// --- Adding a note. ---

function addNote() {
  settle();
  if (selected) return openCard(selected);
  // Without a selection the note is about the caret's line, as in Focal.
  let start = text.lastIndexOf("\n", caret - 1) + 1;
  let end = text.indexOf("\n", start);
  if (start === end) [start, end] = [end + 1, text.indexOf("\n", end + 1)];
  start += text.slice(start, end).match(/^(# |- \[[ x]\] )?/)[0].length;
  openCard([start, end]);
}
function openCard(range, note = null) {
  draft = { range, note };
  selected = null;
  holding = false;
  el("add").hidden = true;
  draw();
  const card = el("card");
  card.hidden = false;
  el("note").value = note?.text ?? "";
  el("save").textContent = note ? "Save Note" : "Add Note";
  const quote = note?.quote ?? text.slice(...range);
  const short = quote.length > 60 ? quote.slice(0, 57).trim() + "…" : quote;
  el("card-title").textContent = `Note on “${short.replaceAll("\n", " ")}”`;
  const passage = [...doc.querySelectorAll(".pending")].at(-1) ?? doc.firstElementChild;
  place(card, [...passage.getClientRects()].at(-1));
  el("note").focus({ preventScroll: true });
  card.scrollIntoView({ block: "nearest" });
}
function closeCard() {
  draft = null;
  el("card").hidden = true;
  draw();
}
function saveNote() {
  const said = el("note").value.trim();
  const { range, note } = draft;
  if (said && note) note.text = said;
  else if (said)
    notes.push({ line: lineAt(range[0]), quote: text.slice(...range), text: said });
  if (said) {
    notes.sort((a, b) => a.line - b.line);
    notesChanged();
    done.add("note");
    countAction("add-note");
    say(note ? "Note saved." : "Note added. Add another, or choose Copy for Agent.");
  }
  finishCard(range);
}
function finishCard(range) {
  closeCard();
  doc.focus({ preventScroll: true });
  if (range) placeCaret(range[1]);
}
for (const name of ["pointerdown", "mousedown"])
  el("add").addEventListener(name, (event) => {
    holding = true;
    if (name === "mousedown") event.preventDefault();
  });
el("add").addEventListener("pointercancel", () => (holding = false));
el("add").addEventListener("click", () => openCard(selected));
el("line-note").addEventListener("click", addNote);
el("cancel").addEventListener("click", () => finishCard(draft.range));
el("card").addEventListener("submit", (event) => {
  event.preventDefault();
  saveNote();
});
el("note").addEventListener("keydown", (event) => {
  if (event.key === "Escape") finishCard(draft.range);
  else if (event.key === "Enter" && !event.shiftKey && !event.isComposing) saveNote();
  else return;
  event.preventDefault();
});

// --- The agent's edit, and stepping through it. ---

const quoted = (parts) => parts.map((part) => `“${part}”`).join(", ");
function step(by) {
  const count = changes.hunks.length;
  if (!count) return;
  current = current === null ? (by > 0 ? 0 : count - 1) : (current + by + count) % count;
  const range = changes.hunks[current];
  const within = ([at]) => at >= range[0] && at <= range[1];
  const added = changes.inserted.filter(within).map((part) => text.slice(...part).replace(/^- \[ \] /, ""));
  const deleted = changes.deleted.filter(within).map(([, was]) => was.trim());
  draw();
  el("doc").classList.remove("arriving");
  say(
    `Change ${current + 1} of ${count}. Added ${quoted(added)}.` +
      (deleted.length ? ` Deleted ${quoted(deleted)}.` : ""),
  );
  doc.querySelector(".current").scrollIntoView({ block: "nearest" });
}
el("run").addEventListener("click", () => {
  closeCard();
  text = AFTER;
  changes = compare(BEFORE, AFTER);
  done.add("changes");
  caret = text.indexOf("We ship");
  doc.classList.add("arriving");
  draw();
  doc.querySelectorAll(".new").forEach((word, n) => (word.style.animationDelay = n * 110 + "ms"));
  say(
    "Green words are new. A red mark shows where text was deleted. Now select a few words and add a note.",
  );
  countAction("changes");
  // The button just turned itself off, so hand focus to the first change.
  el("count").focus({ preventScroll: true });
});
el("count").addEventListener("click", () => step(1));
el("next").addEventListener("click", () => step(1));
el("previous").addEventListener("click", () => step(-1));
el("dismiss").addEventListener("click", () => {
  changes = none();
  current = null;
  draw();
  say("Changes dismissed. The agent’s text stays in the file.");
  doc.focus({ preventScroll: true });
});

el("copy").addEventListener("click", async () => {
  const prompt = agentPrompt();
  el("prompt").textContent = prompt;
  el("handoff").hidden = false;
  try {
    await navigator.clipboard.writeText(prompt);
  } catch {
    getSelection().selectAllChildren(el("prompt"));
    el("prompt").focus({ preventScroll: true });
    say("The prompt below is selected. Use your device’s Copy action.");
    return;
  }
  countAction("copy-feedback");
  if (prompt !== agentPrompt()) return;
  done.add("copy");
  draw();
  el("copy").textContent = "Copied";
  el("handoff").scrollIntoView({ block: "nearest" });
  say("Copied. Paste it into your agent, and Focal will mark what it changes next.");
});

function reset() {
  text = BEFORE;
  changes = none();
  notes = [];
  current = draft = selected = null;
  caret = text.indexOf("We ship");
  done = new Set();
  notesChanged();
  el("card").hidden = true;
  el("add").hidden = true;
  doc.classList.remove("arriving");
  draw();
}
el("reset").addEventListener("click", () => {
  reset();
  say("Back to the plan as it was. Run the agent’s edit to see what it changes.");
  el("run").focus({ preventScroll: true });
});
reset();

// --- The rest of the page. ---

for (const button of document.querySelectorAll("[data-copy]"))
  button.addEventListener("click", async () => {
    const command = button.previousElementSibling;
    try {
      await navigator.clipboard.writeText(command.textContent);
      button.textContent = "Copied";
      el("copied").textContent = "Command copied.";
      setTimeout(() => {
        button.textContent = "Copy";
        el("copied").textContent = "";
      }, 2200);
    } catch {
      getSelection().selectAllChildren(command);
      el("copied").textContent = "Command selected. Use your device’s Copy action.";
    }
  });

// Focus mode for a paragraph: the sentence nearest the reading line is bright.
const sentences = [...el("sentences").children];
let waiting = false;
function focusSentence() {
  waiting = false;
  const middle = innerHeight * 0.5;
  const distance = (node) => {
    const { top, bottom } = node.getBoundingClientRect();
    return Math.abs((top + bottom) / 2 - middle);
  };
  const nearest = sentences.reduce((a, b) => (distance(b) < distance(a) ? b : a));
  for (const node of sentences) node.classList.toggle("bright", node === nearest);
}
function queueFocus() {
  if (!waiting) requestAnimationFrame(focusSentence);
  waiting = true;
}
el("sentences").classList.add("focused");
addEventListener("scroll", queueFocus, { passive: true });
addEventListener("resize", queueFocus);
focusSentence();
