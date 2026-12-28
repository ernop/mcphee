// Contenteditable adapter for personalized-spelling: a linear text + DOM-point
// map so analyze(), attachPanel(), Control-tap, and range highlighting share
// one string. Native textareas and inputs keep their own .value and mirror.
(function (global) {
  "use strict";

  var SKIP_RE = /[\u200B\u200C\u200D\uFEFF]/;
  var BLOCK_RE = /^(DIV|P|LI|H[1-6]|BLOCKQUOTE|PRE|TR|SECTION|ARTICLE|HEADER|FOOTER|DT|DD|UL|OL)$/;

  function focusNoScroll(el) {
    try {
      el.focus({ preventScroll: true });
    } catch (err) {
      el.focus();
    }
  }

  function serialize(root) {
    var text = "";
    var points = [];

    function push(ch, node, offset) {
      text += ch;
      points.push({ node: node, offset: offset });
    }

    function walk(node) {
      if (node.nodeType === 3) {
        var v = node.nodeValue || "";
        for (var i = 0; i < v.length; i++) {
          if (SKIP_RE.test(v.charAt(i))) continue;
          push(v.charAt(i), node, i);
        }
        return;
      }
      if (node.nodeType !== 1) return;
      if (node.nodeName === "BR") {
        push("\n", node, 0);
        return;
      }
      var children = node.childNodes;
      for (var j = 0; j < children.length; j++) {
        var child = children[j];
        if (
          j > 0 &&
          child.nodeType === 1 &&
          BLOCK_RE.test(child.nodeName) &&
          text.length &&
          text.charAt(text.length - 1) !== "\n"
        ) {
          push("\n", child, 0);
        }
        walk(child);
      }
    }

    walk(root);
    return { text: text, points: points };
  }

  function boundPoint(points, index, atEnd) {
    if (!points.length) return null;
    if (index < 0) index = 0;
    if (index >= points.length) {
      var last = points[points.length - 1];
      var extra = last.node.nodeType === 3 ? 1 : 0;
      return { node: last.node, offset: last.offset + extra };
    }
    if (atEnd && index > 0) {
      var prev = points[index - 1];
      var off = prev.node.nodeType === 3 ? prev.offset + 1 : 0;
      return { node: prev.node, offset: off };
    }
    return { node: points[index].node, offset: points[index].offset };
  }

  function selectOffsets(root, start, end) {
    var ser = serialize(root);
    var a = boundPoint(ser.points, start, false);
    var b = boundPoint(ser.points, end, true);
    if (!a || !b) {
      focusNoScroll(root);
      return false;
    }
    var range = document.createRange();
    try {
      range.setStart(a.node, Math.min(a.offset, a.node.nodeType === 3 ? a.node.nodeValue.length : 0));
      range.setEnd(b.node, Math.min(b.offset, b.node.nodeType === 3 ? b.node.nodeValue.length : 0));
    } catch (err) {
      return false;
    }
    focusNoScroll(root);
    var sel = window.getSelection();
    sel.removeAllRanges();
    sel.addRange(range);
    return true;
  }

  function rangeIndex(ser, node, offset) {
    if (!ser.points.length) return 0;
    for (var i = 0; i < ser.points.length; i++) {
      var p = ser.points[i];
      if (p.node === node && p.offset >= offset) return i;
    }
    var lastOnNode = -1;
    for (var j = 0; j < ser.points.length; j++) {
      if (ser.points[j].node === node) lastOnNode = j;
    }
    if (lastOnNode >= 0) return lastOnNode + 1;
    try {
      var probe = document.createRange();
      probe.setStart(ser.points[0].node, ser.points[0].offset);
      probe.setEnd(node, offset);
      var prefix = probe.toString().replace(SKIP_RE, "");
      return Math.min(prefix.length, ser.points.length);
    } catch (err) {
      return ser.points.length;
    }
  }

  function caretOffsets(root) {
    var sel = window.getSelection();
    if (!sel || sel.rangeCount === 0) {
      var len = serialize(root).text.length;
      return { start: len, end: len };
    }
    var range = sel.getRangeAt(0);
    if (!root.contains(range.commonAncestorContainer) && root !== range.commonAncestorContainer) {
      var n = serialize(root).text.length;
      return { start: n, end: n };
    }
    var ser = serialize(root);
    var start = rangeIndex(ser, range.startContainer, range.startOffset);
    var end = rangeIndex(ser, range.endContainer, range.endOffset);
    if (end < start) {
      var t = start;
      start = end;
      end = t;
    }
    return { start: start, end: end };
  }

  function rangeFor(root, start, end, cachedSer) {
    var ser = cachedSer || serialize(root);
    if (start < 0 || end > ser.points.length || start >= end) return null;
    var a = ser.points[start];
    var b = ser.points[end - 1];
    if (!a || !b) return null;
    var range = document.createRange();
    try {
      range.setStart(a.node, a.offset);
      var endOff = b.node.nodeType === 3 ? b.offset + 1 : 0;
      range.setEnd(b.node, endOff);
    } catch (err) {
      return null;
    }
    return range;
  }

  function isTextareaLike(el) {
    if (!el || el.nodeType !== 1) return false;
    var tag = el.tagName;
    if (tag === "TEXTAREA") return true;
    if (tag === "INPUT") {
      var type = (el.type || "text").toLowerCase();
      return type === "text" || type === "search" || type === "url" || type === "email" || type === "tel" || type === "";
    }
    return false;
  }

  function isEditable(el) {
    if (!el || el.nodeType !== 1) return false;
    if (isTextareaLike(el)) return el.type !== "password";
    var ce = el.getAttribute("contenteditable");
    if (ce === "false") return false;
    if (el.isContentEditable) return true;
    if (ce === "true" || ce === "" || ce === "plaintext-only") return true;
    if (el.getAttribute("role") === "textbox") return true;
    return false;
  }

  // Matches only the root editable element (never a plain container div, and
  // never an inner child block that merely inherits contenteditable).
  function isEditableRoot(el) {
    if (!el || el.nodeType !== 1) return false;
    if (isTextareaLike(el)) return el.type !== "password";
    var ce = el.getAttribute("contenteditable");
    if (ce === "false") return false;
    if (ce === "true" || ce === "" || ce === "plaintext-only") return true;
    if (el.getAttribute("role") === "textbox") return true;
    if (el.isContentEditable && (!el.parentElement || !el.parentElement.isContentEditable)) return true;
    return false;
  }

  function adapt(el) {
    if (isTextareaLike(el) || el.__mcpheeAdapted) return el;
    el.__mcpheeAdapted = true;
    el.__mcpheePrevSpellcheckAttr = el.hasAttribute("spellcheck") ? el.getAttribute("spellcheck") : null;
    Object.defineProperty(el, "value", {
      configurable: true,
      get: function () { return serialize(el).text; },
    });
    Object.defineProperty(el, "selectionStart", {
      configurable: true,
      get: function () { return caretOffsets(el).start; },
    });
    Object.defineProperty(el, "selectionEnd", {
      configurable: true,
      get: function () { return caretOffsets(el).end; },
    });
    Object.defineProperty(el, "selectionDirection", {
      configurable: true,
      get: function () { return "none"; },
    });
    el.setSelectionRange = function (start, end) {
      selectOffsets(el, start, end == null ? start : end);
    };
    if (el.spellcheck !== undefined) el.spellcheck = false;
    return el;
  }

  function unadapt(el) {
    if (!el || !el.__mcpheeAdapted) return;
    var prevAttr = el.__mcpheePrevSpellcheckAttr;
    delete el.__mcpheeAdapted;
    delete el.__mcpheePrevSpellcheckAttr;
    delete el.value;
    delete el.selectionStart;
    delete el.selectionEnd;
    delete el.selectionDirection;
    delete el.setSelectionRange;
    if (prevAttr === null) {
      el.removeAttribute("spellcheck");
    } else if (prevAttr !== undefined) {
      el.setAttribute("spellcheck", prevAttr);
    }
  }

  var MARK_CLASS = {
    misspelled: "mcphee-ce-box-misspelled",
    unknown: "mcphee-ce-box-unknown",
    doublespace: "mcphee-ce-box-doublespace",
    capitalization: "mcphee-ce-box-capitalization",
    punctuation: "mcphee-ce-box-punctuation",
    echo: "mcphee-ce-box-echo",
    obscure: "mcphee-ce-box-obscure",
    culture: "mcphee-ce-box-culture",
    caps: "mcphee-ce-box-caps",
    obscureRepeat: "mcphee-ce-box-obscure",
  };

  function typingCaretOf(el) {
    var pos = caretOffsets(el);
    return pos.start === pos.end ? pos.start : null;
  }

  function scrollContainerFor(el) {
    var cur = el;
    while (cur && cur !== document.documentElement && cur !== document.body) {
      var ov = getComputedStyle(cur).overflowY;
      if ((ov === "auto" || ov === "scroll") && cur.scrollHeight > cur.clientHeight + 1) {
        return cur;
      }
      cur = cur.parentElement;
    }
    return null;
  }

  function attachRangeOverlay(el, checker, opts) {
    var renderOpts = {
      profile: opts && opts.profile,
      rules: opts && opts.rules,
      checkers: opts && opts.checkers,
      originGroups: opts && opts.originGroups,
    };
    function rulesSignature(o) {
      return JSON.stringify({
        p: o.profile || null,
        r: o.rules || null,
        c: o.checkers || null,
        g: o.originGroups || null,
      });
    }
    var layer = document.createElement("div");
    layer.className = "mcphee-ce-layer";
    layer.setAttribute("aria-hidden", "true");
    document.documentElement.appendChild(layer);

    var enabled = true;
    var integrityFailed = false;
    var paintDeferred = false;
    var boxes = [];
    var hoveredStarts = new Set();
    var lastText = null;
    var lastCaretKey = null;
    var lastIssues = [];
    var lastRulesSig = rulesSignature(renderOpts);
    var rafId = 0;

    function clearLayer() {
      while (layer.firstChild) layer.removeChild(layer.firstChild);
      boxes = [];
    }

    function hide() {
      layer.style.visibility = "hidden";
    }

    function show() {
      layer.style.visibility = enabled && !integrityFailed && !paintDeferred ? "visible" : "hidden";
    }

    function issueClass(issue) {
      if (issue.kind === "origin") return "mcphee-ce-origin-" + issue.originGroup;
      if (issue.kind === "word") return MARK_CLASS[issue.classification] || MARK_CLASS.misspelled;
      return MARK_CLASS[issue.kind] || MARK_CLASS.misspelled;
    }

    function paintIssues(text, issues) {
      clearLayer();
      if (!issues.length) {
        integrityFailed = false;
        paintDeferred = false;
        show();
        return;
      }
      var fieldRect = el.getBoundingClientRect();
      var vh = window.innerHeight || document.documentElement.clientHeight || 0;
      if (fieldRect.width < 2 || fieldRect.height < 2 || fieldRect.bottom < 0 || (vh > 0 && fieldRect.top > vh)) {
        paintDeferred = true;
        hide();
        return;
      }
      var ser = serialize(el);
      if (ser.text !== text) {
        integrityFailed = true;
        hide();
        return;
      }
      var ok = true;
      for (var i = 0; i < issues.length; i++) {
        var issue = issues[i];
        var range = rangeFor(el, issue.start, issue.end, ser);
        if (!range) { ok = false; break; }
        var got = range.toString().replace(SKIP_RE, "");
        var want = text.slice(issue.start, issue.end).replace(/\n/g, "");
        var gotNorm = got.replace(/\n/g, "");
        if (gotNorm !== want && got !== text.slice(issue.start, issue.end)) {
          ok = false;
          break;
        }
        var rects = range.getClientRects();
        if (!rects.length) { ok = false; break; }
        for (var r = 0; r < rects.length; r++) {
          var rect = rects[r];
          if (rect.width < 1 && rect.height < 1) continue;
          var box = document.createElement("div");
          box.className = "mcphee-ce-box " + issueClass(issue)
            + (hoveredStarts.has(issue.start) ? " mcphee-ce-box-hover" : "");
          box.dataset.start = String(issue.start);
          box.style.left = rect.left + "px";
          box.style.top = rect.top + "px";
          box.style.width = rect.width + "px";
          box.style.height = rect.height + "px";
          layer.appendChild(box);
          boxes.push(box);
        }
      }
      if (!ok) {
        if (!integrityFailed) {
          console.warn("personalized-spelling: contenteditable highlight mapping failed; hiding highlights rather than showing them misaligned.");
        }
        integrityFailed = true;
        paintDeferred = false;
        clearLayer();
        hide();
        return;
      }
      integrityFailed = false;
      paintDeferred = false;
      show();
    }

    function caretStateKey(text) {
      var c = typingCaretOf(el);
      if (c === null) return "sel";
      var start = c, end = c;
      while (start > 0 && /[\p{L}\p{M}\p{N}_'\u2019]/u.test(text.charAt(start - 1))) start--;
      while (end < text.length && /[\p{L}\p{M}\p{N}_'\u2019]/u.test(text.charAt(end))) end++;
      return start + ":" + end;
    }

    function refresh(force) {
      if (!enabled || !el.isConnected || !isEditableRoot(el)) {
        clearLayer();
        hide();
        return;
      }
      var text = el.value;
      var caretKey = caretStateKey(text);
      if (!force && !integrityFailed && text === lastText && caretKey === lastCaretKey) {
        return;
      }
      var issues;
      try {
        var optsForRun = Object.assign({}, renderOpts, { caret: typingCaretOf(el), includeFixes: false });
        issues = checker.analyze(text, optsForRun);
        if (checker.origins && typeof checker.originMarks === "function") {
          var origins = checker.originMarks(text, optsForRun, issues);
          if (origins.length) issues = issues.concat(origins);
        }
      } catch (err) {
        integrityFailed = true;
        paintDeferred = false;
        clearLayer();
        hide();
        return;
      }
      lastText = text;
      lastCaretKey = caretKey;
      lastIssues = issues;
      paintIssues(text, issues);
    }

    // Reposition existing marks cheaply on scroll/resize without re-running
    // full Hunspell/phrase/caps analysis.
    function scheduleReposition() {
      if (!enabled || !el.isConnected || rafId) return;
      if (!lastIssues.length && !boxes.length && !paintDeferred && !integrityFailed) return;
      rafId = requestAnimationFrame(function () {
        rafId = 0;
        if (!enabled || !el.isConnected) return;
        var text = el.value;
        if (text !== lastText || integrityFailed) {
          refresh(true);
          return;
        }
        paintIssues(lastText, lastIssues);
      });
    }

    function onInput() { refresh(false); }
    function onSelectionChange() {
      var a = document.activeElement;
      if (a === el || (el.contains && el.contains(a))) refresh(false);
    }

    el.addEventListener("input", onInput);
    el.addEventListener("scroll", scheduleReposition, { capture: true, passive: true });
    window.addEventListener("scroll", scheduleReposition, { capture: true, passive: true });
    window.addEventListener("resize", scheduleReposition, { passive: true });
    var resizeObserver = new ResizeObserver(scheduleReposition);
    resizeObserver.observe(el);
    var pollTimer = setInterval(function () {
      if (!document.hidden) refresh(false);
    }, 700);
    document.addEventListener("selectionchange", onSelectionChange);

    var unbindControlTap = global.McPhee && global.McPhee.bindControlTap
      ? global.McPhee.bindControlTap(el, function () {
          if (!enabled) return;
          checker.applyNearestBackwardFix(el, {
            profile: renderOpts.profile,
            rules: renderOpts.rules,
            checkers: renderOpts.checkers,
          });
        })
      : function () {};

    var unbindWordChooser = global.McPhee && global.McPhee.bindWordChooser
      ? global.McPhee.bindWordChooser(el, checker, {
          isEnabled: function () { return enabled; },
          getAnchorRect: function (start, end) {
            var r = rangeFor(el, start, end);
            return r ? r.getBoundingClientRect() : null;
          },
          onApplied: function () { refresh(true); },
        })
      : function () {};

    if (!(opts && opts.deferInitialRefresh)) refresh(true);

    return {
      refresh: refresh,
      scrollToOffset: function (offset) {
        var range = rangeFor(el, offset, Math.min(offset + 1, (el.value || "").length || 1));
        if (!range) return;
        var rect = range.getBoundingClientRect();
        var scroller = scrollContainerFor(el);
        if (scroller) {
          var box = scroller.getBoundingClientRect();
          var target = scroller.scrollTop + (rect.top - box.top) - scroller.clientHeight / 2;
          scroller.scrollTop = Math.max(0, target);
        } else {
          var pageY = window.scrollY + rect.top - window.innerHeight / 2;
          window.scrollTo(window.scrollX, Math.max(0, pageY));
        }
        scheduleReposition();
      },
      hoverStart: function (starts) {
        this.hoverStop();
        starts.forEach(function (s) {
          hoveredStarts.add(s);
          layer.querySelectorAll('[data-start="' + s + '"]').forEach(function (box) {
            box.classList.add("mcphee-ce-box-hover");
          });
        });
      },
      hoverStop: function () {
        hoveredStarts.clear();
        layer.querySelectorAll(".mcphee-ce-box-hover").forEach(function (box) {
          box.classList.remove("mcphee-ce-box-hover");
        });
      },
      visibleStarts: function () {
        var out = new Set();
        var taR = el.getBoundingClientRect();
        var top = Math.max(taR.top, 0);
        var bottom = Math.min(taR.bottom, window.innerHeight || document.documentElement.clientHeight);
        if (bottom <= top) return out;
        boxes.forEach(function (box) {
          var r = box.getBoundingClientRect();
          if (r.bottom >= top && r.top <= bottom) out.add(+box.dataset.start);
        });
        return out;
      },
      setRules: function (o) {
        if (o.profile !== undefined) renderOpts.profile = o.profile;
        if (o.rules !== undefined) renderOpts.rules = o.rules;
        if (o.checkers !== undefined) renderOpts.checkers = o.checkers;
        if (o.originGroups !== undefined) renderOpts.originGroups = o.originGroups;
        var nextSig = rulesSignature(renderOpts);
        var changed = nextSig !== lastRulesSig;
        lastRulesSig = nextSig;
        if (enabled && (lastText === null || changed)) refresh(true);
      },
      setEnabled: function (on) {
        enabled = !!on;
        if (enabled) refresh(true);
        else hide();
      },
      detach: function () {
        if (rafId) cancelAnimationFrame(rafId);
        clearInterval(pollTimer);
        el.removeEventListener("input", onInput);
        el.removeEventListener("scroll", scheduleReposition, true);
        window.removeEventListener("scroll", scheduleReposition, true);
        window.removeEventListener("resize", scheduleReposition);
        resizeObserver.disconnect();
        unbindControlTap();
        unbindWordChooser();
        document.removeEventListener("selectionchange", onSelectionChange);
        layer.remove();
        unadapt(el);
      },
    };
  }

  global.McPheeEditable = {
    serialize: serialize,
    isTextareaLike: isTextareaLike,
    isEditable: isEditable,
    isEditableRoot: isEditableRoot,
    adapt: adapt,
    unadapt: unadapt,
    attachRangeOverlay: attachRangeOverlay,
    rangeFor: rangeFor,
  };
})(typeof window !== "undefined" ? window : this);
