// Shared harness for the Node analysis-layer tests.
//
// What lives here:
//   - makeSandbox(): a minimal browser-ish VM context with mcphee.js + Rust WASM
//     (mcphee_core.wasm), localStorage stubbed, fetch served from local files, and
//     document.execCommand("insertText") wired for native undo-preserving edits.
//   - ok/eq/finish: assertion counters with the ok/FAIL output convention.
//   - Caret notation: tests describe textarea states as plain strings with a
//     "|" marking the caret ("teh |cat"), so expectations read as pictures of
//     the textarea instead of offset arithmetic.
//   - fakeTextarea(): the minimal textarea surface applyFixes/applyEdits need.
"use strict";
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.join(__dirname, "..", "..");
const read = (p) => fs.readFileSync(path.join(root, p), "utf8");
const readBytes = (p) => fs.readFileSync(path.join(root, p));

function makeSandbox() {
  const storage = new Map();
  const doc = {
    activeElement: null,
    hidden: false,
    addEventListener() {},
    removeEventListener() {},
    execCommand(command, unused, replacement) {
      const area = doc.activeElement;
      if (!area) return false;
      if (command === "undo") {
        if (!area.history || !area.history.length) return false;
        area.value = area.history.pop();
        return true;
      }
      if (command !== "insertText") return false;
      if (area.history) area.history.push(area.value);
      area.value = area.value.slice(0, area.selectionStart)
        + replacement + area.value.slice(area.selectionEnd);
      area.selectionStart = area.selectionEnd = area.selectionStart + replacement.length;
      if (area.dispatchEvent) area.dispatchEvent(new sandbox.Event("input"));
      return true;
    },
  };
  const sandbox = {
    console,
    WebAssembly,
    TextEncoder,
    TextDecoder,
    Uint8Array,
    ArrayBuffer,
    localStorage: {
      getItem: (k) => (storage.has(k) ? storage.get(k) : null),
      setItem: (k, v) => storage.set(k, String(v)),
      removeItem: (k) => storage.delete(k),
    },
    window: {},
    document: doc,
    Event: class Event { constructor(type) { this.type = type; } },
    setTimeout, clearTimeout, setInterval, clearInterval,
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(read("mcphee.js"), sandbox);
  sandbox.fetch = (url) => {
    const raw = String(url);
    const rel = raw.includes("vendor/")
      ? raw.replace(/^.*vendor\//, "vendor/")
      : raw.replace(/^.*\//, "");
    const full = path.join(root, rel);
    if (!fs.existsSync(full)) {
      return Promise.resolve({
        ok: false,
        status: 404,
        text: () => Promise.resolve(""),
        arrayBuffer: () => Promise.resolve(new ArrayBuffer(0)),
      });
    }
    const buf = readBytes(rel);
    return Promise.resolve({
      ok: true,
      status: 200,
      text: () => Promise.resolve(buf.toString("utf8")),
      arrayBuffer: () => Promise.resolve(buf.buffer.slice(buf.byteOffset, buf.byteOffset + buf.byteLength)),
    });
  };
  sandbox.fakeTextarea = (value, caret) => fakeTextarea(value, caret, doc);
  return sandbox;
}

let failures = 0;

function ok(cond, label) {
  console.log((cond ? "ok    " : "FAIL  ") + label);
  if (!cond) failures++;
}

function eq(got, want, label) {
  ok(got === want, label + (got === want ? "" : " (got " + JSON.stringify(got) + ", want " + JSON.stringify(want) + ")"));
}

function finish() {
  console.log(failures ? "\n" + failures + " FAILURES" : "\nALL PASS");
  process.exit(failures ? 1 : 0);
}

// --- caret notation ---

function fromNotation(s) {
  const caret = s.indexOf("|");
  if (caret < 0) throw new Error('caret notation requires a "|": ' + s);
  return { text: s.slice(0, caret) + s.slice(caret + 1), caret };
}

function toNotation(text, caret) {
  return text.slice(0, caret) + "|" + text.slice(caret);
}

function fakeTextarea(value, caret, doc) {
  const listeners = new Map();
  const area = {
    value,
    selectionStart: caret,
    selectionEnd: caret,
    selectionDirection: "none",
    scrollTop: 0,
    scrollLeft: 0,
    readOnly: false,
    disabled: false,
    history: [],
    focus() { if (doc) doc.activeElement = this; },
    setSelectionRange(s, e, d) {
      this.selectionStart = s;
      this.selectionEnd = e;
      if (d !== undefined) this.selectionDirection = d;
    },
    setRangeText() {
      throw new Error("Non-undoable setRangeText fallback must not run");
    },
    addEventListener(type, fn) {
      if (!listeners.has(type)) listeners.set(type, new Set());
      listeners.get(type).add(fn);
    },
    removeEventListener(type, fn) {
      if (listeners.has(type)) listeners.get(type).delete(fn);
    },
    dispatchEvent(ev) {
      if (listeners.has(ev.type)) listeners.get(ev.type).forEach((fn) => fn(ev));
    },
  };
  area.focus();
  return area;
}

module.exports = { root, read, makeSandbox, ok, eq, finish, fromNotation, toNotation, fakeTextarea };
