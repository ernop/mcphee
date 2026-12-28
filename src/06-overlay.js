  // ---------- overlay rendering ----------

  var MIRRORED_STYLES = [
    "fontFamily", "fontSize", "fontWeight", "fontStyle", "letterSpacing",
    "lineHeight", "textTransform", "wordSpacing", "textIndent",
    "whiteSpace", "overflowWrap", "wordBreak", "tabSize", "direction",
    "paddingTop", "paddingRight", "paddingBottom", "paddingLeft",
    "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth",
    "borderRadius",
  ];

  Checker.prototype.renderHtml = function (text, opts) {
    var runOpts = Object.assign({}, opts || {}, { includeFixes: false });
    var issues = this.analyze(text, runOpts);
    var marks = issues.slice();
    if (this.origins) {
      var origins = this.originMarks(text, runOpts, issues);
      for (var oi = 0; oi < origins.length; oi++) marks.push(origins[oi]);
    }
    marks.sort(function (a, b) { return a.start - b.start || a.end - b.end; });
    var out = [];
    var last = 0;
    for (var i = 0; i < marks.length; i++) {
      var issue = marks[i];
      if (issue.start < last) continue;
      out.push(escapeHtml(text.slice(last, issue.start)));
      if (issue.kind === "doublespace") {
        out.push('<mark class="mcphee-mark-doublespace" data-start="' + issue.start + '">'
          + text.slice(issue.start, issue.end) + "</mark>");
      } else if (issue.kind === "origin") {
        out.push('<mark class="mcphee-mark-origin mcphee-mark-origin-' + issue.originGroup
          + '" data-start="' + issue.start + '" data-origin="' + issue.originCode + '">'
          + escapeHtml(text.slice(issue.start, issue.end)) + "</mark>");
      } else {
        var cls = issue.kind === "word" ? issue.classification : issue.kind;
        out.push('<mark class="mcphee-mark-' + cls + '" data-start="' + issue.start + '">'
          + escapeHtml(text.slice(issue.start, issue.end)) + "</mark>");
      }
      last = issue.end;
    }
    out.push(escapeHtml(text.slice(last)));
    out.push("\n");
    return out.join("");
  };

  // Wraps the textarea in a positioning host and slides a mirrored backdrop
  // underneath it. Native typing, selection, and undo stay untouched.
  Checker.prototype.attach = function (textarea, opts) {
    var self = this;
    var renderOpts = Object.assign({}, opts || {});
    var computed = getComputedStyle(textarea);

    var host = document.createElement("div");
    host.className = "mcphee-host";
    var backdrop = document.createElement("div");
    backdrop.className = "mcphee-backdrop";
    backdrop.setAttribute("aria-hidden", "true");

    function mirrorStyles() {
      // Measure typography while .mcphee-textarea is present so host rules
      // targeting that class apply, then drop it briefly to read the real
      // backgroundColor instead of transparent.
      MIRRORED_STYLES.forEach(function (prop) {
        backdrop.style[prop] = computed[prop];
      });
      var wasTransparent = textarea.classList.contains("mcphee-textarea");
      if (wasTransparent) textarea.classList.remove("mcphee-textarea");
      backdrop.style.boxSizing = "border-box";
      backdrop.style.background = computed.backgroundColor;
      if (wasTransparent) textarea.classList.add("mcphee-textarea");
    }

    function rulesSignature(o) {
      return JSON.stringify({
        p: o.profile || null,
        r: o.rules || null,
        c: o.checkers || null,
        g: o.originGroups || null,
      });
    }

    textarea.parentNode.insertBefore(host, textarea);
    host.appendChild(backdrop);
    host.appendChild(textarea);
    mirrorStyles();
    textarea.classList.add("mcphee-textarea");

    var lastRendered = null;
    var lastCaretWord = null;
    var enabled = (opts && opts.enabled !== undefined) ? !!opts.enabled : true;
    var lastRulesSig = rulesSignature(renderOpts);
    textarea.spellcheck = !enabled;

    function caretWordKey() {
      var span = wordAtCaret(textarea.value, typingCaret(textarea));
      return span ? span.start + ":" + span.end : "";
    }

    function exactClientSize(rounded, rectSize, borderA, borderB) {
      var frac = (rectSize - borderA - borderB) % 1;
      return rounded + frac - (frac >= 0.5 ? 1 : 0);
    }

    function syncGeometry() {
      var bl = parseFloat(computed.borderLeftWidth) || 0;
      var br = parseFloat(computed.borderRightWidth) || 0;
      var bt = parseFloat(computed.borderTopWidth) || 0;
      var bb = parseFloat(computed.borderBottomWidth) || 0;
      var rect = textarea.getBoundingClientRect();
      var hostRect = host.getBoundingClientRect();
      var hostComputed = getComputedStyle(host);
      var hbl = parseFloat(hostComputed.borderLeftWidth) || 0;
      var hbt = parseFloat(hostComputed.borderTopWidth) || 0;
      backdrop.style.left = (rect.left - hostRect.left - hbl) + "px";
      backdrop.style.top = (rect.top - hostRect.top - hbt) + "px";
      backdrop.style.width =
        (exactClientSize(textarea.clientWidth, rect.width, bl, br) + bl + br) + "px";
      backdrop.style.height =
        (exactClientSize(textarea.clientHeight, rect.height, bt, bb) + bt + bb) + "px";
    }

    // ----- overlay integrity: never display misaligned highlights -----
    var integrityFailed = false;

    function contentHeight(el) {
      var prevHeight = el.style.height;
      var prevMinHeight = el.style.minHeight;
      var prevFlex = el.style.flex;
      var prevScrollTop = el.scrollTop;
      el.style.flex = "none";
      el.style.height = "0px";
      el.style.minHeight = "0px";
      var h = el.scrollHeight;
      el.style.height = prevHeight;
      el.style.minHeight = prevMinHeight;
      el.style.flex = prevFlex;
      el.scrollTop = prevScrollTop;
      return h;
    }

    // Keep the host pinned at its current height while the textarea is
    // collapsed so ancestors and the page never clamp their scroll position.
    function contentHeights() {
      var pinned = getComputedStyle(host).height;
      var prevHeight = host.style.height;
      var prevMinHeight = host.style.minHeight;
      var prevMaxHeight = host.style.maxHeight;
      host.style.height = pinned;
      host.style.minHeight = pinned;
      host.style.maxHeight = pinned;
      var heights = { backdrop: contentHeight(backdrop), textarea: contentHeight(textarea) };
      host.style.height = prevHeight;
      host.style.minHeight = prevMinHeight;
      host.style.maxHeight = prevMaxHeight;
      return heights;
    }

    function originParity() {
      var taRect = textarea.getBoundingClientRect();
      var bdRect = backdrop.getBoundingClientRect();
      return Math.abs(bdRect.left - taRect.left) <= 1.5
        && Math.abs(bdRect.top - taRect.top) <= 1.5;
    }

    function verifyIntegrity() {
      if (backdrop.textContent !== textarea.value + "\n") return false;
      if (!originParity()) return false;
      if (!textarea.value) return true;
      var heights = contentHeights();
      return Math.abs(heights.backdrop - heights.textarea) <= 2;
    }

    function applyVisibility() {
      backdrop.style.visibility = enabled && !integrityFailed ? "visible" : "hidden";
    }

    function syncScroll() {
      backdrop.scrollTop = textarea.scrollTop;
      backdrop.scrollLeft = textarea.scrollLeft;
    }

    function isPasswordInput() {
      return textarea.tagName === "INPUT" && (textarea.type || "").toLowerCase() === "password";
    }

    function refresh(force) {
      if (isPasswordInput()) {
        backdrop.innerHTML = "";
        backdrop.style.visibility = "hidden";
        lastRendered = null;
        return;
      }
      if (!enabled) return;
      if (force === true || integrityFailed) {
        mirrorStyles();
        lastRendered = null;
      }
      var prevW = backdrop.style.width;
      var prevH = backdrop.style.height;
      var prevL = backdrop.style.left;
      var prevT = backdrop.style.top;
      syncGeometry();
      var geomChanged = backdrop.style.width !== prevW || backdrop.style.height !== prevH
        || backdrop.style.left !== prevL || backdrop.style.top !== prevT;
      var wordKey = caretWordKey();
      if (geomChanged || textarea.value !== lastRendered || wordKey !== lastCaretWord) {
        var ok = false;
        var renderError = null;
        try {
          renderOpts.caret = typingCaret(textarea);
          backdrop.innerHTML = self.renderHtml(textarea.value, renderOpts);
          syncGeometry();
          if (!verifyIntegrity()) {
            mirrorStyles();
            backdrop.innerHTML = self.renderHtml(textarea.value, renderOpts);
            syncGeometry();
          }
          ok = verifyIntegrity();
        } catch (err) {
          renderError = err;
        }
        lastRendered = textarea.value;
        lastCaretWord = wordKey;
        if (!ok && !integrityFailed) {
          var failedHeights = renderError ? null : contentHeights();
          console.warn("McPhee: overlay integrity check failed; hiding highlights rather than showing them misaligned.", renderError || {
            contentParity: backdrop.textContent === textarea.value + "\n",
            originParity: originParity(),
            backdropContentHeight: failedHeights.backdrop,
            textareaContentHeight: failedHeights.textarea,
          });
        }
        integrityFailed = !ok;
        applyVisibility();
      }
      syncScroll();
    }

    function onEvent() { refresh(); }
    function onScroll() {
      if (!enabled) return;
      syncScroll();
    }

    textarea.addEventListener("input", onEvent);
    textarea.addEventListener("scroll", onScroll);
    var resizeObserver = new ResizeObserver(function () {
      refresh();
    });
    resizeObserver.observe(textarea);
    var pollTimer = setInterval(refresh, 700);

    function onSelectionChange() {
      if (document.activeElement !== textarea) return;
      if (caretWordKey() !== lastCaretWord) refresh();
    }
    document.addEventListener("selectionchange", onSelectionChange);

    function caretRectForOffset(start, end) {
      if (isPasswordInput()) {
        backdrop.innerHTML = "";
        backdrop.style.visibility = "hidden";
        return null;
      }
      if (enabled) {
        refresh();
      } else {
        mirrorStyles();
        backdrop.textContent = textarea.value + "\n";
        syncGeometry();
        lastRendered = null;
      }
      syncScroll();
      var walker = document.createTreeWalker(backdrop, NodeFilter.SHOW_TEXT);
      var remaining = start;
      var node;
      while ((node = walker.nextNode())) {
        var len = node.nodeValue.length;
        if (remaining <= len) {
          var range = document.createRange();
          var sOff = Math.max(0, Math.min(remaining, len));
          var eOff = Math.max(sOff, Math.min(sOff + Math.max(1, (end || start) - start), len));
          range.setStart(node, sOff);
          range.setEnd(node, eOff);
          var rect = range.getBoundingClientRect();
          if (rect && (rect.width > 0 || rect.height > 0)) return rect;
          break;
        }
        remaining -= len;
      }
      return null;
    }

    var unbindControlTap = bindControlTap(textarea, function () {
      if (!enabled) return;
      self.applyNearestBackwardFix(textarea, {
        profile: renderOpts.profile,
        rules: renderOpts.rules,
        checkers: renderOpts.checkers,
      });
    });

    var unbindWordChooser = bindWordChooser(textarea, self, {
      isEnabled: function () { return enabled; },
      getAnchorRect: caretRectForOffset,
      onApplied: function () { refresh(true); },
    });

    applyVisibility();
    if (enabled && !(opts && opts.deferInitialRefresh)) refresh();

    function scrollToOffset(offset) {
      if (isPasswordInput()) {
        backdrop.innerHTML = "";
        backdrop.style.visibility = "hidden";
        return;
      }
      if (enabled) {
        refresh();
      } else {
        mirrorStyles();
        backdrop.textContent = textarea.value + "\n";
        syncGeometry();
        lastRendered = null;
      }
      var walker = document.createTreeWalker(backdrop, NodeFilter.SHOW_TEXT);
      var remaining = offset;
      var node;
      while ((node = walker.nextNode())) {
        var len = node.nodeValue.length;
        if (remaining <= len) {
          var range = document.createRange();
          range.setStart(node, Math.max(0, Math.min(remaining, len)));
          range.collapse(true);
          var rect = range.getBoundingClientRect();
          var backdropRect = backdrop.getBoundingClientRect();
          var y = rect.top - backdropRect.top + backdrop.scrollTop;
          textarea.scrollTop = Math.max(0, y - textarea.clientHeight / 2);
          syncScroll();
          return;
        }
        remaining -= len;
      }
    }

    function hoverStart(starts) {
      hoverStop();
      if (!enabled) return;
      starts.forEach(function (s) {
        var m = backdrop.querySelector('mark[data-start="' + s + '"]');
        if (m) m.classList.add("mcphee-mark-hover");
      });
    }

    function hoverStop() {
      backdrop.querySelectorAll(".mcphee-mark-hover").forEach(function (m) {
        m.classList.remove("mcphee-mark-hover");
      });
    }

    function visibleStarts() {
      var out = new Set();
      var taR = textarea.getBoundingClientRect();
      var top = Math.max(taR.top, 0);
      var bottom = Math.min(taR.bottom, window.innerHeight || document.documentElement.clientHeight);
      if (bottom <= top) return out;
      backdrop.querySelectorAll("mark").forEach(function (m) {
        var r = m.getBoundingClientRect();
        if (r.bottom >= top && r.top <= bottom) out.add(+m.dataset.start);
      });
      return out;
    }

    return {
      refresh: refresh,
      scrollToOffset: scrollToOffset,
      hoverStart: hoverStart,
      hoverStop: hoverStop,
      visibleStarts: visibleStarts,
      setRules: function (o) {
        if (o.profile !== undefined) renderOpts.profile = o.profile;
        if (o.rules !== undefined) renderOpts.rules = o.rules;
        if (o.checkers !== undefined) renderOpts.checkers = o.checkers;
        if (o.originGroups !== undefined) renderOpts.originGroups = o.originGroups;
        var nextSig = rulesSignature(renderOpts);
        var changed = nextSig !== lastRulesSig;
        lastRulesSig = nextSig;
        if (enabled && (lastRendered === null || changed)) refresh(true);
      },
      setEnabled: function (on) {
        var next = !!on;
        if (next === enabled && (!enabled || lastRendered !== null)) return;
        enabled = next;
        applyVisibility();
        textarea.spellcheck = !enabled;
        if (enabled) refresh(true);
      },
      detach: function () {
        clearInterval(pollTimer);
        resizeObserver.disconnect();
        textarea.removeEventListener("input", onEvent);
        textarea.removeEventListener("scroll", onScroll);
        document.removeEventListener("selectionchange", onSelectionChange);
        unbindControlTap();
        unbindWordChooser();
        textarea.classList.remove("mcphee-textarea");
        textarea.spellcheck = true;
        host.parentNode.insertBefore(textarea, host);
        host.remove();
      },
    };
  };
