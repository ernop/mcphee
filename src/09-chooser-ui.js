  // ---------- Ctrl+Space floating word-origin synonym chooser (DOM shell) ----------

  function extractSentenceAround(text, start, end) {
    if (!text) return "";
    var lo = start;
    while (lo > 0 && !/[.!?\n]/.test(text.charAt(lo - 1))) lo--;
    var hi = end;
    while (hi < text.length && !/[.!?\n]/.test(text.charAt(hi))) hi++;
    if (hi < text.length && /[.!?]/.test(text.charAt(hi))) hi++;
    return text.slice(lo, hi).trim();
  }

  function extractPrevWord(text, start) {
    if (!text || start <= 0) return "";
    var left = text.slice(Math.max(0, start - 32), start).trimEnd();
    var m = /([A-Za-z]+)$/.exec(left);
    return m ? m[1].toLowerCase() : "";
  }

  function wordSpanAtCaretOrSelection(text, selStart, selEnd) {
    if (!text) return null;
    if (typeof selStart !== "number" || typeof selEnd !== "number") return null;
    if (selStart !== selEnd) {
      var s = Math.min(selStart, selEnd);
      var e = Math.max(selStart, selEnd);
      while (s < e && /\s/.test(text.charAt(s))) s++;
      while (e > s && /\s/.test(text.charAt(e - 1))) e--;
      var slice = text.slice(s, e);
      if (/^[A-Za-z]+(?:['\u2019][A-Za-z]+)*$/.test(slice)) {
        return { word: slice, start: s, end: e };
      }
      return null;
    }
    var span = wordAtCaret(text, selStart);
    if (!span || !span.value || !/^[A-Za-z]+(?:['\u2019][A-Za-z]+)*$/.test(span.value)) return null;
    return { word: span.value, start: span.start, end: span.end };
  }

  Checker.prototype.lookupContextualSynonyms = function (params) {
    var self = this;
    if (!params || !params.word) {
      return Promise.reject(new Error("McPhee: contextual synonym lookup requires a target word"));
    }
    if (typeof self.contextualSynonyms !== "function") {
      return Promise.reject(new Error("Contextual AI synonyms are not configured."));
    }
    // Always ensure the thesaurus is loaded before normalizing contextual synonyms in Rust.
    var ensureThesaurus = self.thesaurus ? Promise.resolve(self.thesaurus) : self.loadThesaurus();
    return Promise.all([
      ensureThesaurus,
      Promise.resolve(self.contextualSynonyms({
        word: params.word,
        sentence: params.sentence || "",
        slot: params.slot || "base",
        slotLabel: params.slotLabel || "",
        origin: params.origin || null,
      })),
    ]).then(function (pair) {
      var raw = pair[1];
      var groups;
      var model = "";
      if (raw && typeof raw === "object" && typeof raw.content === "string") {
        if (typeof raw.model === "string") model = raw.model;
        raw = raw.content;
      }
      if (typeof raw === "string") {
        groups = self._dispatch("normalizeContextualSynonyms", {
          word: params.word,
          rawText: raw,
        });
        if (!groups) {
          throw new Error("Model returned non-JSON contextual synonyms.");
        }
        if (!model) {
          try {
            var parsedStr = JSON.parse(raw);
            if (parsedStr && typeof parsedStr.model === "string") model = parsedStr.model;
          } catch (e) { /* optional model field */ }
        }
      } else if (raw && typeof raw === "object") {
        if (typeof raw.model === "string") model = raw.model;
        groups = self._dispatch("normalizeContextualSynonyms", {
          word: params.word,
          payload: raw,
        });
      } else {
        throw new Error("Model returned non-JSON contextual synonyms.");
      }
      return {
        word: params.word,
        model: model,
        groups: groups,
      };
    });
  };

  function computeCaretAnchorRect(textarea) {
    var taRect = textarea.getBoundingClientRect();
    if (textarea.tagName !== "TEXTAREA" && textarea.tagName !== "INPUT" && typeof window !== "undefined" && window.getSelection) {
      var sel = window.getSelection();
      if (sel && sel.rangeCount > 0) {
        var r = sel.getRangeAt(0).getBoundingClientRect();
        if (r && (r.width > 0 || r.height > 0)) return r;
      }
    }
    return {
      left: taRect.left + 12,
      right: taRect.left + 120,
      top: taRect.top + 8,
      bottom: Math.min(taRect.bottom, taRect.top + 38),
    };
  }

  Checker.prototype.openWordChooser = function (textarea, opts) {
    var self = this;
    opts = opts || {};
    if (!textarea || textarea.readOnly || textarea.disabled) return null;
    var text = textarea.value || "";
    var span = wordSpanAtCaretOrSelection(text, textarea.selectionStart, textarea.selectionEnd);
    if (!span) return null;

    if (typeof document !== "undefined" && document.__mcpheeCloseChooser) {
      document.__mcpheeCloseChooser();
    }

    var prevWord = extractPrevWord(text, span.start);
    var sentence = extractSentenceAround(text, span.start, span.end);
    var anchorRect = typeof opts.getAnchorRect === "function"
      ? (opts.getAnchorRect(span.start, span.end) || computeCaretAnchorRect(textarea))
      : computeCaretAnchorRect(textarea);

    var pop = document.createElement("div");
    pop.className = "mcphee-chooser";
    pop.setAttribute("role", "dialog");
    pop.setAttribute("aria-label", "Word origin synonyms for " + span.word);

    var header = document.createElement("div");
    header.className = "mcphee-chooser-head";
    var titleWrap = document.createElement("div");
    titleWrap.className = "mcphee-chooser-title-wrap";
    var titleEl = document.createElement("span");
    titleEl.className = "mcphee-chooser-word";
    titleEl.textContent = span.word;
    var metaEl = document.createElement("span");
    metaEl.className = "mcphee-chooser-meta";
    metaEl.textContent = "Loading thesaurus\u2026";
    titleWrap.append(titleEl, metaEl);

    var actions = document.createElement("div");
    actions.className = "mcphee-chooser-actions";

    var aiBtn = document.createElement("button");
    aiBtn.type = "button";
    aiBtn.className = "mcphee-panel-btn mcphee-chooser-ai-btn";
    aiBtn.textContent = "Context (AI)";
    aiBtn.title = typeof self.contextualSynonyms === "function"
      ? "Ask configured model for context-matched synonyms grouped by origin"
      : "Configure a local or API AI endpoint in extension settings to enable contextual synonyms";
    if (typeof self.contextualSynonyms !== "function") {
      aiBtn.disabled = true;
    }

    var closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "mcphee-panel-btn mcphee-chooser-close";
    closeBtn.textContent = "\u00d7";
    closeBtn.title = "Close (Escape)";

    actions.append(aiBtn, closeBtn);
    header.append(titleWrap, actions);

    var body = document.createElement("div");
    body.className = "mcphee-chooser-body";

    var aiSection = document.createElement("div");
    aiSection.className = "mcphee-chooser-ai-section";
    aiSection.style.display = "none";

    pop.append(header, aiSection, body);
    document.body.appendChild(pop);

    function positionPopover() {
      var vw = window.innerWidth || document.documentElement.clientWidth || 1024;
      var vh = window.innerHeight || document.documentElement.clientHeight || 768;
      var popW = Math.min(460, vw - 16);
      pop.style.width = popW + "px";
      var left = Math.max(8, Math.min(anchorRect.left, vw - popW - 8));
      var spaceBelow = vh - anchorRect.bottom - 12;
      var top;
      if (spaceBelow >= 180 || spaceBelow >= anchorRect.top) {
        top = Math.min(vh - 60, anchorRect.bottom + 6);
      } else {
        var h = pop.offsetHeight || 220;
        top = Math.max(8, anchorRect.top - h - 6);
      }
      pop.style.left = left + "px";
      pop.style.top = top + "px";
    }
    positionPopover();

    var closed = false;
    function close(restoreFocus) {
      if (closed) return;
      closed = true;
      document.removeEventListener("mousedown", onDocMouseDown, true);
      document.removeEventListener("keydown", onDocKeyDown, true);
      window.removeEventListener("scroll", onWinScroll, true);
      if (document.__mcpheeCloseChooser === closeRef) document.__mcpheeCloseChooser = null;
      pop.remove();
      if (restoreFocus !== false) focusNoScroll(textarea);
    }
    var closeRef = function () { close(false); };
    document.__mcpheeCloseChooser = closeRef;

    function onDocMouseDown(ev) {
      if (!pop.contains(ev.target)) close(false);
    }
    function onWinScroll(ev) {
      if (ev.target && pop.contains(ev.target)) return;
      positionPopover();
    }
    function onDocKeyDown(ev) {
      if (ev.key === "Escape") {
        ev.preventDefault();
        ev.stopPropagation();
        close(true);
      }
    }
    closeBtn.addEventListener("click", function () { close(true); });
    document.addEventListener("mousedown", onDocMouseDown, true);
    document.addEventListener("keydown", onDocKeyDown, true);
    window.addEventListener("scroll", onWinScroll, true);

    function applyChoice(chosenText, stratumId, sourceTag, chosenItem) {
      var currentText = textarea.value || "";
      if (currentText.slice(span.start, span.end) !== span.word) {
        metaEl.textContent = "Text changed; re-open Ctrl+Space.";
        return;
      }
      var opId = createOperationId("syn");
      var applied = applyEdits(textarea, [{ start: span.start, end: span.end, to: chosenText }]);
      if (applied) {
        self._emitTelemetry({
          kind: sourceTag === "ai" ? "synonym_ai_chosen" : "synonym_chosen",
          before_word: span.word,
          after_word: chosenText,
          operation_id: opId,
          outcome: "applied",
          stratum: stratumId,
          origin_code: chosenItem && chosenItem.code ? chosenItem.code : "",
        });
        if (typeof opts.onApplied === "function") opts.onApplied(chosenText);
      }
      close(true);
    }

    function renderGroupRows(container, groups, sourceTag) {
      for (var g = 0; g < groups.length; g++) {
        var grp = groups[g];
        var row = document.createElement("div");
        row.className = "mcphee-chooser-group";
        var lbl = document.createElement("span");
        lbl.className = "mcphee-chooser-group-label mcphee-chooser-group-" + grp.id;
        lbl.textContent = grp.label;
        var chips = document.createElement("div");
        chips.className = "mcphee-chooser-chips";
        for (var j = 0; j < grp.items.length; j++) {
          (function (item, stratumId) {
            var btn = document.createElement("button");
            btn.type = "button";
            btn.className = "mcphee-panel-btn mcphee-chooser-chip mcphee-chooser-chip-" + stratumId;
            btn.textContent = item.text;
            btn.title = item.ancestry
              ? item.label + " (" + item.ancestry + ")"
              : item.label;
            btn.addEventListener("click", function () {
              applyChoice(item.text, stratumId, sourceTag, item);
            });
            chips.appendChild(btn);
          })(grp.items[j], grp.id);
        }
        row.append(lbl, chips);
        container.appendChild(row);
      }
    }

    var loadedResult = null;
    aiBtn.addEventListener("click", function (ev) {
      if (ev && ev.isTrusted === false) return;
      if (typeof self.contextualSynonyms !== "function") return;
      aiBtn.disabled = true;
      aiSection.style.display = "";
      aiSection.innerHTML = "";
      var status = document.createElement("div");
      status.className = "mcphee-chooser-status";
      status.textContent = "Querying configured model for context-matched synonyms\u2026";
      aiSection.appendChild(status);
      positionPopover();

      self.lookupContextualSynonyms({
        word: span.word,
        sentence: sentence,
        slot: loadedResult ? loadedResult.slot : "base",
        slotLabel: loadedResult ? loadedResult.slotLabel : "",
        origin: loadedResult ? loadedResult.origin : null,
      }).then(function (res) {
        if (closed) return;
        aiBtn.disabled = false;
        aiSection.innerHTML = "";
        var aiHead = document.createElement("div");
        aiHead.className = "mcphee-chooser-sense-head";
        aiHead.textContent = res.model
          ? "In context (" + res.model + ")"
          : "In context (AI)";
        aiSection.appendChild(aiHead);
        if (!res.groups.length) {
          var empty = document.createElement("div");
          empty.className = "mcphee-chooser-status";
          empty.textContent = "No contextual synonyms returned.";
          aiSection.appendChild(empty);
        } else {
          renderGroupRows(aiSection, res.groups, "ai");
        }
        positionPopover();
      }).catch(function (err) {
        if (closed) return;
        aiBtn.disabled = false;
        aiSection.innerHTML = "";
        var errEl = document.createElement("div");
        errEl.className = "mcphee-chooser-error";
        errEl.textContent = err && err.message ? err.message : String(err);
        aiSection.appendChild(errEl);
        positionPopover();
      });
    });

    self.loadThesaurus().then(function () {
      if (closed) return;
      var res = self.lookupSynonyms(span.word, { prevWord: prevWord, sentence: sentence });
      loadedResult = res;
      body.innerHTML = "";
      if (!res) {
        metaEl.textContent = "No entry found.";
        return;
      }
      var metaParts = [];
      if (res.origin) {
        if (res.origin.ancestry) {
          metaParts.push(res.origin.label + " (" + res.origin.ancestry + ")");
        } else {
          metaParts.push(res.origin.label);
        }
      }
      if (res.slotLabel) metaParts.push(res.slotLabel);
      metaEl.textContent = metaParts.join(" \u00b7 ") || "Origin unknown";

      if (!res.senses.length) {
        var none = document.createElement("div");
        none.className = "mcphee-chooser-status";
        none.textContent = "No offline synonym clusters for \"" + span.word + "\".";
        body.appendChild(none);
      } else {
        for (var si = 0; si < res.senses.length; si++) {
          var s = res.senses[si];
          var block = document.createElement("div");
          block.className = "mcphee-chooser-sense";
          var sh = document.createElement("div");
          sh.className = "mcphee-chooser-sense-head";
          sh.textContent = s.gloss ? (s.posLabel + " \u00b7 " + s.gloss) : s.posLabel;
          block.appendChild(sh);
          renderGroupRows(block, s.groups, "offline");
          body.appendChild(block);
        }
      }
      positionPopover();
      var firstChip = pop.querySelector(".mcphee-chooser-chip");
      if (firstChip) firstChip.focus({ preventScroll: true });
    }).catch(function (err) {
      if (closed) return;
      metaEl.textContent = "Thesaurus load failed";
      body.innerHTML = "";
      var errEl = document.createElement("div");
      errEl.className = "mcphee-chooser-error";
      errEl.textContent = err && err.message ? err.message : String(err);
      body.appendChild(errEl);
      positionPopover();
    });

    return { close: close, element: pop };
  };

  function bindWordChooser(textarea, checker, opts) {
    opts = opts || {};
    function onKeyDown(e) {
      if (!e.ctrlKey || e.altKey || e.metaKey || e.shiftKey || e.isComposing) return;
      if (e.code !== "Space" && e.key !== " ") return;
      if (typeof opts.isEnabled === "function" && !opts.isEnabled()) return;
      if (!checker.thesaurus && !checker.thesaurusUrl) return;
      var opened = checker.openWordChooser(textarea, opts);
      if (opened) {
        e.preventDefault();
        e.stopPropagation();
      }
    }
    textarea.addEventListener("keydown", onKeyDown, true);
    return function () {
      textarea.removeEventListener("keydown", onKeyDown, true);
    };
  }
