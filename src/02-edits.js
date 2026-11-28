  // ---------- undo-preserving edits and Control-tap gesture ----------

  function focusNoScroll(el) {
    try {
      el.focus({ preventScroll: true });
    } catch (e) {
      el.focus();
    }
  }

  // Replaces textarea[start..end) with `replacement` through the browser's
  // native editing pipeline so Ctrl+Z survives. If the browser refuses the
  // native edit, leave the text unchanged rather than falling back to
  // setRangeText or .value, which would silently destroy native undo.
  function replaceRange(textarea, start, end, replacement) {
    var hasWindow = typeof window !== "undefined" && typeof window.scrollTo === "function";
    var winX = hasWindow ? window.scrollX : 0;
    var winY = hasWindow ? window.scrollY : 0;
    focusNoScroll(textarea);
    textarea.setSelectionRange(start, end);
    var expected = textarea.value.slice(0, start) + replacement + textarea.value.slice(end);
    var inputSeen = false;
    function onInput() { inputSeen = true; }
    if (textarea.addEventListener) textarea.addEventListener("input", onInput);
    try {
      document.execCommand("insertText", false, replacement);
    } catch (e) { /* A refused native edit must not become a non-undoable edit. */ }
    finally {
      if (textarea.removeEventListener) textarea.removeEventListener("input", onInput);
    }
    var applied = textarea.value === expected;
    if (applied && !inputSeen && textarea.dispatchEvent) {
      textarea.dispatchEvent(new Event("input", { bubbles: true }));
    }
    if (hasWindow && (window.scrollX !== winX || window.scrollY !== winY)) {
      window.scrollTo(winX, winY);
    }
    return applied;
  }

  // Plans non-overlapping edits against one immutable snapshot so earlier
  // length changes cannot shift later offsets.
  function planEdits(text, edits) {
    var ordered = edits.slice().sort(function (a, b) { return a.start - b.start || b.end - a.end; });
    var accepted = [];
    var end = 0;
    var parts = [];
    ordered.forEach(function (edit) {
      if (edit.start < end || edit.end <= edit.start || edit.end > text.length) return;
      if (edit.to === text.slice(edit.start, edit.end)) return;
      parts.push(text.slice(end, edit.start), edit.to);
      accepted.push(edit);
      end = edit.end;
    });
    parts.push(text.slice(end));
    return { text: parts.join(""), edits: accepted };
  }

  function positionAfterEdits(position, edits) {
    var delta = 0;
    for (var i = 0; i < edits.length; i++) {
      var edit = edits[i];
      if (position <= edit.start) break;
      if (position < edit.end) return edit.start + delta + edit.to.length;
      delta += edit.to.length - (edit.end - edit.start);
    }
    return position + delta;
  }

  // Maps a caret position through a rewrite using common prefix/suffix.
  function caretAfterRewrite(oldText, newText, caret) {
    var max = Math.min(oldText.length, newText.length);
    var p = 0;
    while (p < max && oldText.charCodeAt(p) === newText.charCodeAt(p)) p++;
    var s = 0;
    while (s < max - p
      && oldText.charCodeAt(oldText.length - 1 - s) === newText.charCodeAt(newText.length - 1 - s)) s++;
    if (caret <= p) return caret;
    if (caret >= oldText.length - s) return newText.length - (oldText.length - caret);
    return newText.length - s;
  }

  // Applies non-overlapping edits in one minimal-span native transaction while
  // preserving selection direction, textarea scroll, and window scroll.
  function applyEdits(textarea, edits) {
    if (textarea.readOnly || textarea.disabled) return false;
    var text = textarea.value;
    var plan = planEdits(text, edits);
    if (plan.text === text) return false;
    var start = positionAfterEdits(textarea.selectionStart, plan.edits);
    var end = positionAfterEdits(textarea.selectionEnd, plan.edits);
    var originalStart = textarea.selectionStart;
    var originalEnd = textarea.selectionEnd;
    var direction = textarea.selectionDirection;
    var top = textarea.scrollTop;
    var left = textarea.scrollLeft;
    var hasWindow = typeof window !== "undefined" && typeof window.scrollTo === "function";
    var winX = hasWindow ? window.scrollX : 0;
    var winY = hasWindow ? window.scrollY : 0;
    var first = plan.edits[0].start;
    var last = plan.edits[plan.edits.length - 1].end;
    var applied = replaceRange(textarea, first, last,
      plan.text.slice(first, plan.text.length - (text.length - last)));
    textarea.setSelectionRange(applied ? start : originalStart, applied ? end : originalEnd, direction);
    if (typeof top === "number") textarea.scrollTop = top;
    if (typeof left === "number") textarea.scrollLeft = left;
    if (hasWindow && (window.scrollX !== winX || window.scrollY !== winY)) {
      window.scrollTo(winX, winY);
    }
    return applied;
  }

  // A bare Control tap is one brief, uninterrupted Control press and release.
  // Any chord, held modifier, pointer/wheel action, clipboard event, focus
  // change, text/caret change, uncertain IME event without a physical Control
  // code, or holding Control longer than maxTapMs cancels the gesture so
  // keyboard shortcuts and aborted chords never trigger a correction.
  var DEFAULT_CONTROL_TAP_MAX_MS = 450;

  function bindControlTap(textarea, onTap, opts) {
    opts = opts || {};
    var maxTapMs = typeof opts.maxTapMs === "number" ? opts.maxTapMs : DEFAULT_CONTROL_TAP_MAX_MS;
    var now = typeof opts.now === "function" ? opts.now : Date.now;
    var held = new Set();
    var chordKeys = new Set();
    var gesture = null;

    function fieldFocused() {
      var a = document.activeElement;
      return a === textarea || !!(textarea.contains && textarea.contains(a));
    }

    function controlKey(e) {
      if (e.code && e.code !== "Unidentified") return /^Control(?:Left|Right)$/.test(e.code);
      return e.key === "Control";
    }

    function isControlId(id) {
      return id === "ControlLeft" || id === "ControlRight" || id === "Control";
    }

    function anyControlHeld() {
      var found = false;
      held.forEach(function (k) { if (isControlId(k)) found = true; });
      return found;
    }

    function keyId(e) {
      return e.code && e.code !== "Unidentified" ? e.code : e.key;
    }

    function modifiers(e) {
      return !!(e.altKey || e.metaKey || e.shiftKey || e.isComposing
        || (e.getModifierState && e.getModifierState("AltGraph")));
    }

    function cancel() { gesture = null; }
    function reset() { cancel(); held.clear(); chordKeys.clear(); }

    function keydown(e) {
      if ((e.key === "Process" || e.key === "Unidentified")
        && (!e.code || e.code === "Unidentified")) {
        // Uncertain IME keydown: cancel this gesture without adding a phantom
        // key to `held` (IME notifications often have no matching keyup).
        cancel();
        return;
      }
      var id = keyId(e);
      var wasDown = held.has(id);
      if (!controlKey(e)) {
        if (anyControlHeld() || e.ctrlKey) chordKeys.add(id);
        held.add(id);
        cancel();
        return;
      }
      held.add(id);
      if (modifiers(e)) { cancel(); return; }
      // Repeats or IME duplicates must never re-arm a cancelled chord.
      if (wasDown || e.repeat) return;
      if (held.size !== 1 || !fieldFocused()
        || textarea.selectionStart !== textarea.selectionEnd) { cancel(); return; }
      gesture = {
        id: id,
        text: textarea.value,
        caret: textarea.selectionStart,
        startedAt: now(),
      };
    }

    function keyup(e) {
      var tap = gesture;
      var id = keyId(e);
      held.delete(id);
      chordKeys.delete(id);
      cancel();
      if (controlKey(e) && !anyControlHeld()) {
        // Keys pressed during an aborted or browser-intercepted Control chord
        // may never deliver a keyup; purge them when Control releases so
        // future bare taps are never poisoned.
        chordKeys.forEach(function (k) { held.delete(k); });
        chordKeys.clear();
      }
      if (!tap || !controlKey(e) || tap.id !== id || held.size
        || modifiers(e) || e.ctrlKey || !fieldFocused()
        || textarea.disabled || textarea.readOnly || textarea.value !== tap.text
        || textarea.selectionStart !== tap.caret || textarea.selectionEnd !== tap.caret) return;
      if (maxTapMs > 0 && now() - tap.startedAt > maxTapMs) return;
      onTap();
    }

    function selectionChanged() {
      if (gesture && (textarea.selectionStart !== gesture.caret || textarea.selectionEnd !== gesture.caret)) {
        cancel();
      }
    }

    function visibilityChanged() {
      if (document.hidden) reset();
    }

    var listeners = [
      [window, "keydown", keydown],
      [window, "keyup", keyup],
      [window, "blur", reset],
      [window, "pointerdown", cancel],
      [window, "mousedown", cancel],
      [window, "mouseup", cancel],
      [window, "contextmenu", cancel],
      [window, "wheel", cancel],
      [textarea, "blur", reset],
      [textarea, "focusout", cancel],
      [textarea, "input", reset],
      [textarea, "copy", cancel],
      [textarea, "cut", cancel],
      [textarea, "paste", cancel],
      [textarea, "compositionstart", cancel],
      [document, "selectionchange", selectionChanged],
      [document, "visibilitychange", visibilityChanged],
    ];
    listeners.forEach(function (l) { l[0].addEventListener(l[1], l[2], { capture: true }); });
    return function () {
      reset();
      listeners.forEach(function (l) { l[0].removeEventListener(l[1], l[2], { capture: true }); });
    };
  }
