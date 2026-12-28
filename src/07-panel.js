  // ---------- issues panel ----------

  function mergeCheckerMaps(base, override) {
    var out = {};
    if (base) {
      Object.keys(base).forEach(function (id) {
        out[id] = Object.assign({}, base[id]);
        if (base[id] && base[id].params) out[id].params = Object.assign({}, base[id].params);
      });
    }
    if (override) {
      Object.keys(override).forEach(function (id) {
        var prev = out[id] || {};
        out[id] = Object.assign({}, prev, override[id]);
        if (prev.params || (override[id] && override[id].params)) {
          out[id].params = Object.assign({}, prev.params, override[id].params);
        }
      });
    }
    return Object.keys(out).length ? out : undefined;
  }

  Checker.prototype.attachPanel = function (config) {
    var self = this;
    var textarea = config.textarea;
    var container = config.container;
    var analyzeOpts = {
      profile: config.profile,
      rules: config.rules,
      checkers: config.checkers,
    };

    container.classList.add("mcphee-panel");

    var formalityKey = config.formalityStorageKey || "mcphee_formality";
    var overridesKey = config.ruleOverridesStorageKey || "mcphee_rule_overrides";
    var currentProfile = null;
    var ruleOverrides = {};
    try {
      var storedProfile = localStorage.getItem(formalityKey);
      if (storedProfile && PROFILES[storedProfile]) currentProfile = storedProfile;
      ruleOverrides = JSON.parse(localStorage.getItem(overridesKey) || "{}") || {};
    } catch (e) { ruleOverrides = {}; }
    if (!currentProfile) currentProfile = config.profile || "standard";

    var showConfig = false;
    var showIgnored = false;
    var showOriginDetails = false;
    var activeCategory = "all";
    var selectedOriginGroups = new Set();
    var confirmUnignoreAll = false;
    var detached = false;
    var confirmTimer = null;
    var undoTimers = new Set();

    var capsReview = null;
    var capsUndo = [];
    var capsRedo = [];

    function persistOverrides() {
      writeStorageJson(overridesKey, ruleOverrides);
    }

    function effectiveCheckerOverrides() {
      var legacyParams = ruleOverrides.params || {};
      var legacyCheckers = {};
      if (typeof legacyParams.echoWindowWords === "number" && legacyParams.echoWindowWords > 0) {
        legacyCheckers.echo = Object.assign({}, legacyCheckers.echo, {
          params: Object.assign({}, legacyCheckers.echo && legacyCheckers.echo.params, { echoWindowWords: legacyParams.echoWindowWords }),
        });
      }
      if (typeof legacyParams.echoCommonRank === "number" && legacyParams.echoCommonRank > 0) {
        legacyCheckers.echo = Object.assign({}, legacyCheckers.echo, {
          params: Object.assign({}, legacyCheckers.echo && legacyCheckers.echo.params, { echoCommonRank: legacyParams.echoCommonRank }),
        });
      }
      if (typeof legacyParams.obscureRank === "number" && legacyParams.obscureRank > 0) {
        legacyCheckers.obscureRepeat = { params: { obscureRank: legacyParams.obscureRank } };
      }
      return mergeCheckerMaps(mergeCheckerMaps(config.checkers, legacyCheckers), ruleOverrides.checkers);
    }

    function activeCheckers() {
      return self.resolveCheckers({
        profile: currentProfile,
        rules: Object.assign({}, config.rules, ruleOverrides.rules),
        checkers: effectiveCheckerOverrides(),
      });
    }

    function applyRuleState() {
      analyzeOpts.profile = currentProfile;
      analyzeOpts.rules = Object.assign({}, config.rules, ruleOverrides.rules);
      analyzeOpts.checkers = effectiveCheckerOverrides();
      analyzeOpts.originGroups = selectedOriginGroups.size ? Array.from(selectedOriginGroups) : null;
      if (config.controller && config.controller.setRules) {
        config.controller.setRules({
          profile: analyzeOpts.profile,
          rules: analyzeOpts.rules,
          checkers: analyzeOpts.checkers,
          originGroups: analyzeOpts.originGroups,
        });
      }
    }

    function setFormality(profileId) {
      currentProfile = profileId;
      try { localStorage.setItem(formalityKey, profileId); } catch (e) { /* private mode */ }
      applyRuleState();
      render({ fromAction: true });
    }

    function refreshOverlay() {
      if (config.controller) config.controller.refresh(true);
    }

    function afterAction() {
      refreshOverlay();
      render({ fromAction: true });
      if (config.onChange) config.onChange();
    }

    function replaceAllOccurrences(word, replacement) {
      var applied = self.applyWordReplacement(textarea, word, replacement, analyzeOpts);
      afterAction();
      return applied;
    }

    function replaceGroupOccurrences(word, classification, regionTo, ctxKey, replacement) {
      var analyzeNoCaret = Object.assign({}, analyzeOpts);
      delete analyzeNoCaret.caret;
      var edits = self.analyze(textarea.value, analyzeNoCaret).filter(function (issue) {
        if (issue.kind !== "word" || issue.value !== word || issue.classification !== classification) {
          return false;
        }
        var curReg = issue.regionFix ? issue.regionFix.to : "";
        var curCtx = issue.contextFix ? issue.contextFix.to
          : (issue.contextSuggestions && issue.contextSuggestions.length ? issue.contextSuggestions[0] : "");
        return curReg === (regionTo || "") && curCtx === (ctxKey || "");
      }).map(function (issue) {
        return { start: issue.start, end: issue.end, to: replacement };
      });
      var applied = applyEdits(textarea, edits);
      afterAction();
      return applied;
    }

    function button(label, className, onClick) {
      var b = document.createElement("button");
      b.type = "button";
      b.className = "mcphee-panel-btn " + className;
      b.textContent = label;
      b.addEventListener("click", onClick);
      return b;
    }

    function selectButton(match) {
      return button("select", "mcphee-panel-select", function () {
        var current = self.analyze(textarea.value, Object.assign({}, analyzeOpts, { includeFixes: false })).find(match);
        if (!current) return;
        textarea.focus({ preventScroll: true });
        textarea.setSelectionRange(current.start, current.end);
        if (config.controller && config.controller.scrollToOffset) {
          config.controller.scrollToOffset(current.start);
        }
      });
    }

    // Ignore: persistent per-word mute with a non-shifting 3-second undo pill.
    function ignoreButton(value) {
      return button("ignore", "mcphee-panel-ignore", function () {
        self.ignoreWord(value);
        afterAction();
        showUndoChip(value);
      });
    }

    function showUndoChip(word) {
      container.querySelectorAll(".mcphee-undo-chip").forEach(function (old) { old.remove(); });
      var chip = document.createElement("div");
      chip.className = "mcphee-undo-chip";
      var text = document.createElement("span");
      text.textContent = "ignored \u201c" + word + "\u201d";
      var undo = button("undo ignore", "mcphee-panel-select", function () {
        self.unignoreWord(word);
        chip.remove();
        afterAction();
      });
      chip.appendChild(text);
      chip.appendChild(undo);
      container.appendChild(chip);
      var t = setTimeout(function () {
        undoTimers.delete(t);
        chip.remove();
      }, 3000);
      undoTimers.add(t);
    }

    function panelRow(mainChildren, ignoreBtn, actionBtn, selBtn) {
      var row = document.createElement("div");
      row.className = "mcphee-panel-item";
      var main = document.createElement("span");
      main.className = "mcphee-panel-main";
      mainChildren.forEach(function (c) { main.appendChild(c); });
      row.appendChild(main);
      row.appendChild(ignoreBtn || document.createElement("span"));
      row.appendChild(actionBtn || document.createElement("span"));
      row.appendChild(selBtn);
      return row;
    }

    function wireRow(row) {
      var el = row.el;
      el.addEventListener("mouseenter", function () {
        if (config.controller && config.controller.hoverStart) {
          config.controller.hoverStart(row.spans.map(function (s) { return s[0]; }));
        }
      });
      el.addEventListener("mouseleave", function () {
        if (config.controller && config.controller.hoverStop) config.controller.hoverStop();
      });
      el.addEventListener("click", function (e) {
        if (e.target.closest("button")) return;
        var sel = el.querySelector(".mcphee-panel-select");
        if (sel) sel.click();
      });
    }

    function applyRegionFixes(word, replacement) {
      var analyzeNoCaret = Object.assign({}, analyzeOpts);
      delete analyzeNoCaret.caret;
      var fixes = self.analyze(textarea.value, analyzeNoCaret).filter(function (issue) {
        return issue.kind === "word" && issue.value === word
          && issue.regionFix && issue.regionFix.to === replacement;
      }).map(function (issue) { return issue.regionFix; });
      var applied = applyEdits(textarea, fixes);
      afterAction();
      return applied;
    }

    function wordRow(value, classification, count, regionTo, contextSuggestions, ctxKey, spans) {
      var label = document.createElement("span");
      label.className = "mcphee-panel-word mcphee-panel-word-" + classification;
      label.textContent = count > 1 ? value + " \u00d7" + count : value;
      var main = [label];
      var fixBtns = [];
      var offeredList = [];
      var isScoped = !!(regionTo || ctxKey);
      if (classification === "misspelled" || classification === "unknown") {
        var seen = new Set();
        if (regionTo) {
          seen.add(spellingKey(regionTo));
          offeredList.push(regionTo);
          fixBtns.push(button(regionTo, "mcphee-panel-suggestion", function () {
            if (applyRegionFixes(value, regionTo)) {
              self._emitTelemetry({
                kind: "panel_fix_accepted",
                before_word: value,
                after_word: regionTo,
                offered: offeredList.slice(),
                chosen_rank: 0,
              });
            }
          }));
        }
        var preferred = self.pickCorrection(value, analyzeOpts);
        var suggestions = (contextSuggestions || [])
          .concat(preferred ? [preferred] : [])
          .concat(self.suggest(value, 3, analyzeOpts) || []);
        suggestions.forEach(function (s) {
          var key = spellingKey(s);
          if (seen.has(key) || seen.size >= 3) return;
          seen.add(key);
          var rank = offeredList.length;
          offeredList.push(s);
          fixBtns.push(button(s, "mcphee-panel-suggestion", function () {
            var applied = isScoped
              ? replaceGroupOccurrences(value, classification, regionTo, ctxKey, s)
              : replaceAllOccurrences(value, s);
            if (applied) {
              self._emitTelemetry({
                kind: "panel_fix_accepted",
                before_word: value,
                after_word: s,
                offered: offeredList.slice(),
                chosen_rank: rank,
              });
            }
          }));
        });
      }
      if (!fixBtns.length && value.length > 1 && value === value.toUpperCase()) {
        var normal = value.charAt(0) + value.slice(1).toLowerCase();
        fixBtns.push(button(normal, "mcphee-panel-suggestion", function () {
          if (replaceAllOccurrences(value, normal)) {
            self._emitTelemetry({
              kind: "panel_fix_accepted",
              before_word: value,
              after_word: normal,
              offered: [normal],
              chosen_rank: 0,
            });
          }
        }));
      }
      if (fixBtns.length) {
        var fixes = document.createElement("span");
        fixes.className = "mcphee-panel-fixes";
        fixBtns.forEach(function (b) { fixes.appendChild(b); });
        main.push(fixes);
      }
      var dict = button("+ dict", "mcphee-panel-adddict", function () {
        self.addCustomWord(value);
        afterAction();
      });
      var targetStart = spans && spans.length ? spans[0][0] : -1;
      var sel = selectButton(function (i) {
        if (i.kind !== "word" || i.value !== value) return false;
        return !isScoped || targetStart < 0 || i.start === targetStart;
      });
      return panelRow(main, ignoreButton(value), dict, sel);
    }

    function cultureRow(value, expected, count) {
      var label = document.createElement("span");
      label.className = "mcphee-panel-word mcphee-panel-word-culture";
      label.textContent = count > 1 ? value + " \u00d7" + count : value;
      var fix = button(expected, "mcphee-panel-suggestion", function () {
        if (replaceAllOccurrences(value, expected)) {
          self._emitTelemetry({
            kind: "panel_fix_accepted",
            before_word: value,
            after_word: expected,
            offered: [expected],
            chosen_rank: 0,
          });
        }
      });
      var fixes = document.createElement("span");
      fixes.className = "mcphee-panel-fixes";
      fixes.appendChild(fix);
      var dict = button("+ dict", "mcphee-panel-adddict", function () {
        self.addCustomWord(value);
        afterAction();
      });
      var sel = selectButton(function (i) {
        return i.kind === "culture" && i.value === value;
      });
      return panelRow([label, fixes], ignoreButton(value), dict, sel);
    }

    function formalityChooser() {
      var bar = document.createElement("div");
      bar.className = "mcphee-formality";
      FORMALITY_LEVELS.forEach(function (level) {
        var b = button(level.label, "mcphee-formality-btn", function () {
          setFormality(level.id);
        });
        if (level.id === currentProfile) b.classList.add("mcphee-formality-selected");
        bar.appendChild(b);
      });
      var cfg = button("\u2699 config", "mcphee-formality-config", function () {
        showConfig = !showConfig;
        render({ fromAction: true });
      });
      if (showConfig) cfg.classList.add("mcphee-formality-selected");
      bar.appendChild(cfg);
      return bar;
    }

    function configSection() {
      var box = document.createElement("div");
      box.className = "mcphee-config";
      activeCheckers().forEach(function (c) {
        var block = document.createElement("div");
        block.className = "mcphee-checker";
        var line = document.createElement("label");
        line.className = "mcphee-config-line";
        var cb = document.createElement("input");
        cb.type = "checkbox";
        cb.checked = !!c.enabled;
        cb.addEventListener("change", function () {
          ruleOverrides.checkers = ruleOverrides.checkers || {};
          ruleOverrides.checkers[c.id] = Object.assign({}, ruleOverrides.checkers[c.id], { enabled: cb.checked });
          persistOverrides();
          applyRuleState();
          render({ fromAction: true });
        });
        line.appendChild(cb);
        line.appendChild(document.createTextNode(" " + c.label));
        var order = document.createElement("input");
        order.type = "number";
        order.className = "mcphee-checker-order";
        order.min = "0";
        order.value = String(c.order);
        order.title = "order";
        order.addEventListener("change", function () {
          var v = parseInt(order.value, 10);
          if (!(v >= 0)) return;
          ruleOverrides.checkers = ruleOverrides.checkers || {};
          ruleOverrides.checkers[c.id] = Object.assign({}, ruleOverrides.checkers[c.id], { order: v });
          persistOverrides();
          applyRuleState();
          render({ fromAction: true });
        });
        line.appendChild(order);
        block.appendChild(line);
        (c.params && Object.keys(c.params) || []).forEach(function (key) {
          var spec = (CHECKER_CATALOG.find(function (d) { return d.id === c.id; }).params || [])
            .find(function (p) { return p.key === key; });
          if (!spec) return;
          var pline = document.createElement("label");
          pline.className = "mcphee-config-line mcphee-checker-param";
          var input = document.createElement("input");
          input.type = "number";
          input.min = "1";
          input.value = c.params[key];
          input.addEventListener("change", function () {
            var v = parseInt(input.value, 10);
            if (!(v > 0)) return;
            ruleOverrides.checkers = ruleOverrides.checkers || {};
            var prev = ruleOverrides.checkers[c.id] || {};
            var params = Object.assign({}, prev.params);
            params[key] = v;
            ruleOverrides.checkers[c.id] = Object.assign({}, prev, { params: params });
            persistOverrides();
            applyRuleState();
            afterAction();
          });
          pline.appendChild(input);
          pline.appendChild(document.createTextNode(" " + spec.label));
          block.appendChild(pline);
        });
        box.appendChild(block);
      });
      var reset = button("reset to profile defaults", "mcphee-panel-select", function () {
        ruleOverrides = {};
        persistOverrides();
        applyRuleState();
        afterAction();
      });
      box.appendChild(reset);
      return box;
    }

    function ignoredSection() {
      var box = document.createElement("div");
      box.className = "mcphee-config";
      var words = self.listIgnoredWords();
      if (!words.length) {
        box.appendChild(document.createTextNode("nothing ignored"));
        return box;
      }
      words.forEach(function (w) {
        var line = document.createElement("div");
        line.className = "mcphee-config-line";
        var un = button("unignore", "mcphee-panel-select", function () {
          self.unignoreWord(w);
          afterAction();
        });
        var t = document.createElement("span");
        t.textContent = w + " ";
        line.appendChild(t);
        line.appendChild(un);
        box.appendChild(line);
      });
      var all = button(
        confirmUnignoreAll ? "confirm: unignore all " + words.length : "unignore all",
        "mcphee-panel-ignore",
        function () {
          if (!confirmUnignoreAll) {
            confirmUnignoreAll = true;
            render({ fromAction: true });
            clearTimeout(confirmTimer);
            confirmTimer = setTimeout(function () {
              if (!detached && confirmUnignoreAll) {
                confirmUnignoreAll = false;
                render({ fromAction: true });
              }
            }, 3000);
            return;
          }
          clearTimeout(confirmTimer);
          confirmUnignoreAll = false;
          self.unignoreAll();
          afterAction();
        }
      );
      box.appendChild(all);
      return box;
    }

    // ----- caps tools -----

    function rewriteValue(newText) {
      var value = textarea.value;
      if (newText === value) return;
      var max = Math.min(value.length, newText.length);
      var p = 0;
      while (p < max && value.charCodeAt(p) === newText.charCodeAt(p)) p++;
      var s = 0;
      while (s < max - p
        && value.charCodeAt(value.length - 1 - s) === newText.charCodeAt(newText.length - 1 - s)) s++;
      applyEdits(textarea, [{ start: p, end: value.length - s, to: newText.slice(p, newText.length - s) }]);
      if (textarea.value !== newText) {
        throw new Error("McPhee: caps edit did not produce the expected text");
      }
    }

    function capsCommit(newText) {
      var before = textarea.value;
      if (newText === before) return;
      rewriteValue(newText);
      capsUndo.push({ before: before, after: newText });
      capsRedo = [];
      afterAction();
    }

    function capsCanUndo() {
      var top = capsUndo[capsUndo.length - 1];
      return !!top && textarea.value === top.after;
    }

    function capsCanRedo() {
      var top = capsRedo[capsRedo.length - 1];
      return !!top && textarea.value === top.before;
    }

    function capsUndoStep() {
      if (!capsCanUndo()) return;
      var entry = capsUndo.pop();
      rewriteValue(entry.before);
      capsRedo.push(entry);
      afterAction();
    }

    function capsRedoStep() {
      if (!capsCanRedo()) return;
      var entry = capsRedo.pop();
      rewriteValue(entry.after);
      capsUndo.push(entry);
      afterAction();
    }

    function textSpan(text, className) {
      var el = document.createElement("span");
      if (className) el.className = className;
      el.textContent = text;
      return el;
    }

    function visibleSpaces(s) {
      return s.replace(/ /g, "\u2423");
    }

    function countPart(n, label) {
      var part = document.createElement("span");
      part.className = "mcphee-caps-count";
      part.appendChild(textSpan(String(n), "mcphee-caps-num"));
      part.appendChild(document.createTextNode(" " + label));
      return part;
    }

    function capsPending(value) {
      if (capsReview.textAt !== value) {
        capsReview.skipped = new Set();
        capsReview.textAt = value;
      }
      return self.capsChanges(value, capsReview.styleId, analyzeOpts);
    }

    function capsApplyFromReview(value, chosen) {
      var newText = self.applyCapsChanges(value, chosen);
      var shifted = new Set();
      capsReview.skipped.forEach(function (offset) {
        var delta = 0;
        chosen.forEach(function (c) {
          if (c.start < offset) delta += c.to.length - (c.end - c.start);
        });
        shifted.add(offset + delta);
      });
      capsReview.skipped = shifted;
      capsReview.textAt = newText;
      capsCommit(newText);
    }

    function capsStyleLine(style) {
      var line = document.createElement("div");
      line.className = "mcphee-caps-style";
      line.appendChild(textSpan(style.label, "mcphee-caps-stylename"));
      line.appendChild(textSpan(style.matchPercent === null ? "\u2013" : style.matchPercent + "%", "mcphee-caps-num mcphee-caps-percent"));
      line.appendChild(countPart(style.changes, style.changes === 1 ? "change" : "changes"));
      var open = capsReview && capsReview.styleId === style.id;
      var preview = button("preview", "mcphee-panel-select", function () {
        capsReview = open ? null : { styleId: style.id, skipped: new Set(), textAt: textarea.value };
        render({ fromAction: true });
      });
      if (open) preview.classList.add("mcphee-formality-selected");
      var applyAll = button("apply all", "mcphee-caps-apply", function () {
        capsCommit(self.convertCaps(textarea.value, style.id, analyzeOpts).text);
      });
      applyAll.disabled = style.changes === 0;
      preview.disabled = style.changes === 0 && !open;
      line.appendChild(preview);
      line.appendChild(applyAll);
      return line;
    }

    function capsChangeRow(value, change) {
      var row = document.createElement("div");
      row.className = "mcphee-caps-change";
      var lineStart = value.lastIndexOf("\n", change.start - 1) + 1;
      var lineEnd = value.indexOf("\n", change.end);
      if (lineEnd === -1) lineEnd = value.length;
      var a = Math.max(lineStart, change.start - 16);
      var b = Math.min(lineEnd, change.end + 16);
      var shown = change.kind === "gap" ? visibleSpaces : function (s) { return s; };
      var ctx = document.createElement("span");
      ctx.className = "mcphee-caps-context";
      ctx.appendChild(document.createTextNode((a > lineStart ? "\u2026" : "") + value.slice(a, change.start)));
      ctx.appendChild(textSpan(shown(change.from), "mcphee-caps-from"));
      ctx.appendChild(document.createTextNode(value.slice(change.end, b) + (b < lineEnd ? "\u2026" : "")));
      row.appendChild(ctx);
      row.appendChild(textSpan("\u2192", "mcphee-caps-arrow"));
      row.appendChild(textSpan(shown(change.to), "mcphee-caps-to"));
      row.appendChild(button("apply", "mcphee-caps-apply", function () {
        capsApplyFromReview(textarea.value, [change]);
      }));
      row.appendChild(button("skip", "mcphee-caps-skip", function () {
        capsReview.skipped.add(change.start);
        render({ fromAction: true });
      }));
      row.addEventListener("click", function (e) {
        if (e.target.closest("button")) return;
        textarea.focus({ preventScroll: true });
        textarea.setSelectionRange(change.start, change.end);
        if (config.controller && config.controller.scrollToOffset) {
          config.controller.scrollToOffset(change.start);
        }
      });
      return row;
    }

    function capsReviewList(value) {
      var list = document.createElement("div");
      list.className = "mcphee-caps-review";
      var all = capsPending(value);
      var pending = all.filter(function (c) { return !capsReview.skipped.has(c.start); });
      var head = document.createElement("div");
      head.className = "mcphee-caps-reviewhead";
      head.appendChild(textSpan(capsStyle(capsReview.styleId).label, "mcphee-caps-stylename"));
      head.appendChild(countPart(pending.length, "to review"));
      if (all.length > pending.length) head.appendChild(countPart(all.length - pending.length, "skipped"));
      var applyRest = button("apply all remaining", "mcphee-caps-apply", function () {
        capsApplyFromReview(textarea.value, pending);
      });
      applyRest.disabled = !pending.length;
      head.appendChild(applyRest);
      list.appendChild(head);
      pending.forEach(function (c) { list.appendChild(capsChangeRow(value, c)); });
      return list;
    }

    function capsSection() {
      var value = textarea.value;
      var report = self.capsReport(value, analyzeOpts);
      var box = document.createElement("div");
      box.className = "mcphee-caps";
      var head = document.createElement("div");
      head.className = "mcphee-caps-head";
      head.appendChild(textSpan("caps", "mcphee-caps-title"));
      var observed = report.starts.upper + report.starts.lower + report.gaps.one + report.gaps.two + report.gaps.more;
      head.appendChild(textSpan(
        observed ? (report.consistent ? "consistent" : "mixed") : "no sentences",
        "mcphee-caps-verdict" + (observed && !report.consistent ? " mcphee-caps-mixed" : "")));
      var undo = button("undo", "mcphee-panel-select", capsUndoStep);
      undo.disabled = !capsCanUndo();
      var redo = button("redo", "mcphee-panel-select", capsRedoStep);
      redo.disabled = !capsCanRedo();
      head.appendChild(undo);
      head.appendChild(redo);
      box.appendChild(head);
      if (report.starts.upper + report.starts.lower) {
        var startsLine = document.createElement("div");
        startsLine.className = "mcphee-caps-line";
        startsLine.appendChild(textSpan("sentence starts", "mcphee-caps-label"));
        startsLine.appendChild(countPart(report.starts.upper, "capital"));
        startsLine.appendChild(countPart(report.starts.lower, "lowercase"));
        box.appendChild(startsLine);
      }
      if (report.gaps.one + report.gaps.two + report.gaps.more) {
        var gapsLine = document.createElement("div");
        gapsLine.className = "mcphee-caps-line";
        gapsLine.appendChild(textSpan("after sentence end", "mcphee-caps-label"));
        gapsLine.appendChild(countPart(report.gaps.one, "one space"));
        gapsLine.appendChild(countPart(report.gaps.two, "two spaces"));
        if (report.gaps.more) gapsLine.appendChild(countPart(report.gaps.more, "three+"));
        box.appendChild(gapsLine);
      }
      report.styles.forEach(function (style) { box.appendChild(capsStyleLine(style)); });
      if (capsReview) box.appendChild(capsReviewList(value));
      return box;
    }

    function setOriginOverlay(enabled) {
      ruleOverrides.checkers = ruleOverrides.checkers || {};
      ruleOverrides.checkers.origin = Object.assign({}, ruleOverrides.checkers.origin, { enabled: !!enabled });
      persistOverrides();
      applyRuleState();
      render({ fromAction: true });
    }

    function originsSection() {
      var value = textarea.value;
      var report = self.originReport(value, analyzeOpts);
      var overlayOn = !!rulesFromCheckers(activeCheckers()).origin;
      var box = document.createElement("div");
      box.className = "mcphee-origins";

      var head = document.createElement("div");
      head.className = "mcphee-origins-head";
      head.appendChild(textSpan("origins", "mcphee-origins-title"));
      var summary;
      if (report.germanicPercent === null) {
        summary = report.totalWords > 0
          ? ("0/" + report.totalWords + " known")
          : "no words";
      } else if (report.unknownWords > 0) {
        summary = report.germanicPercent + "% Germanic (" + report.knownWords + "/" + report.totalWords + " known)";
      } else {
        summary = report.germanicPercent + "% Germanic (" + report.knownWords + " words)";
      }
      head.appendChild(textSpan(summary, "mcphee-origins-summary"));

      var overlayBtn = button(overlayOn ? "overlay on" : "show overlay", "mcphee-origins-toggle", function () {
        setOriginOverlay(!overlayOn);
      });
      if (overlayOn) overlayBtn.classList.add("mcphee-formality-selected");
      head.appendChild(overlayBtn);

      if (report.suggestions.length) {
        var detBtn = button("Anglo-Saxon (" + report.suggestions.length + ")", "mcphee-origins-details", function () {
          showOriginDetails = !showOriginDetails;
          render({ fromAction: true });
        });
        if (showOriginDetails) detBtn.classList.add("mcphee-formality-selected");
        head.appendChild(detBtn);
      }
      box.appendChild(head);

      if (report.knownWords) {
        var chips = document.createElement("div");
        chips.className = "mcphee-origin-chips";
        var allChip = button("all", "mcphee-origin-chip", function () {
          selectedOriginGroups.clear();
          applyRuleState();
          render({ fromAction: true });
        });
        if (selectedOriginGroups.size === 0) allChip.classList.add("mcphee-formality-selected");
        chips.appendChild(allChip);

        report.groups.forEach(function (g) {
          if (!g.count) return;
          var chip = button(g.label + " " + g.percent + "%", "mcphee-origin-chip mcphee-origin-chip-" + g.id, function () {
            if (selectedOriginGroups.has(g.id)) selectedOriginGroups.delete(g.id);
            else selectedOriginGroups.add(g.id);
            if (!overlayOn && selectedOriginGroups.size) {
              ruleOverrides.checkers = ruleOverrides.checkers || {};
              ruleOverrides.checkers.origin = Object.assign({}, ruleOverrides.checkers.origin, { enabled: true });
              persistOverrides();
            }
            applyRuleState();
            render({ fromAction: true });
          });
          chip.title = g.count + " word" + (g.count === 1 ? "" : "s") + " — click to filter overlay";
          if (selectedOriginGroups.has(g.id)) chip.classList.add("mcphee-formality-selected");
          chips.appendChild(chip);
        });
        box.appendChild(chips);
      }

      if ((showOriginDetails || overlayOn) && report.suggestions.length) {
        var list = document.createElement("div");
        list.className = "mcphee-origin-list";
        report.suggestions.forEach(function (item) {
          var row = document.createElement("div");
          row.className = "mcphee-origin-row";
          var wordEl = textSpan(
            item.count > 1 ? item.word + " \u00d7" + item.count : item.word,
            "mcphee-panel-word mcphee-mark-origin-" + item.origin.group
          );
          var tagEl = textSpan(item.origin.label, "mcphee-origin-tag");
          var fixes = document.createElement("span");
          fixes.className = "mcphee-panel-fixes";
          item.alternatives.forEach(function (alt) {
            fixes.appendChild(button(alt, "mcphee-panel-suggestion", function () {
              self.applyOriginReplacement(textarea, item.key, alt, analyzeOpts);
              afterAction();
            }));
          });
          var dismiss = button("keep", "mcphee-panel-ignore", function () {
            self.ignoreOriginSuggestion(item.key);
            render({ fromAction: true });
          });
          var sel = button("select", "mcphee-panel-select", function () {
            var span = item.spans[0];
            if (!span) return;
            textarea.focus({ preventScroll: true });
            textarea.setSelectionRange(span[0], span[1]);
            if (config.controller && config.controller.scrollToOffset) {
              config.controller.scrollToOffset(span[0]);
            }
          });
          row.append(wordEl, tagEl, fixes, dismiss, sel);
          row.addEventListener("mouseenter", function () {
            if (config.controller && config.controller.hoverStart) {
              config.controller.hoverStart(item.spans.map(function (s) { return s[0]; }));
            }
          });
          row.addEventListener("mouseleave", function () {
            if (config.controller && config.controller.hoverStop) config.controller.hoverStop();
          });
          row.addEventListener("click", function (e) {
            if (e.target.closest("button")) return;
            sel.click();
          });
          list.appendChild(row);
        });
        box.appendChild(list);
      }

      return box;
    }

    var CATEGORY_ORDER = [
      { id: "spelling", label: "spelling" },
      { id: "names", label: "names" },
      { id: "repetition", label: "repetition" },
      { id: "caps", label: "caps" },
      { id: "spaces", label: "spaces" },
    ];

    function render(renderMeta) {
      if (detached || !isContainerVisible()) return;
      renderMeta = renderMeta || {};
      var issues = self.analyze(textarea.value, Object.assign({}, analyzeOpts, {
        caret: typingCaret(textarea),
      }));
      var scroller = panelScroller();
      var savedScroll = scroller ? scroller.scrollTop : 0;
      container.innerHTML = "";

      var header = document.createElement("div");
      header.className = "mcphee-panel-header";
      var headerLabel = document.createElement("span");
      headerLabel.textContent = issues.length
        ? issues.length + " issue" + (issues.length === 1 ? "" : "s")
        : "no issues";
      header.appendChild(headerLabel);
      var headerBtns = document.createElement("span");
      headerBtns.className = "mcphee-panel-headerbtns";
      var ignoredCount = self.ignoredWords.size;
      if (ignoredCount || showIgnored) {
        var ignoredBtn = button("ignored (" + ignoredCount + ")", "mcphee-panel-ignore", function () {
          showIgnored = !showIgnored;
          confirmUnignoreAll = false;
          render({ fromAction: true });
        });
        if (showIgnored) ignoredBtn.classList.add("mcphee-formality-selected");
        headerBtns.appendChild(ignoredBtn);
      }
      var recheckBtn = button("\u21bb recheck", "mcphee-panel-recheck", function () {
        refreshOverlay();
        render({ fromAction: true });
      });
      recheckBtn.title = "Force full re-analysis and overlay redraw";
      headerBtns.appendChild(recheckBtn);
      header.appendChild(headerBtns);
      container.appendChild(header);

      container.appendChild(formalityChooser());
      if (showConfig) container.appendChild(configSection());
      if (showIgnored) container.appendChild(ignoredSection());
      if (rulesFromCheckers(activeCheckers()).caps) container.appendChild(capsSection());
      if (self.origins) container.appendChild(originsSection());

      var wordGroups = new Map();
      var cultureGroups = new Map();
      var repeatGroups = new Map();
      var doubleSpaces = 0;
      var firstDoubleSpaceStart = null;
      var doubleSpaceSpans = [];
      issues.forEach(function (issue) {
        if (issue.kind === "word") {
          var regKey = issue.regionFix ? issue.regionFix.to : "";
          var ctxKey = issue.contextFix ? issue.contextFix.to
            : (issue.contextSuggestions && issue.contextSuggestions.length ? issue.contextSuggestions[0] : "");
          var key = issue.value + "\u0000" + issue.classification + "\u0000" + regKey + "\u0000" + ctxKey;
          var group = wordGroups.get(key);
          if (group) {
            group.count++;
            group.spans.push([issue.start, issue.end]);
            if (!group.regionTo && issue.regionFix) group.regionTo = issue.regionFix.to;
            if (!group.contextSuggestions && issue.contextSuggestions) group.contextSuggestions = issue.contextSuggestions;
          } else {
            wordGroups.set(key, {
              value: issue.value,
              classification: issue.classification,
              ctxKey: ctxKey,
              count: 1, start: issue.start, spans: [[issue.start, issue.end]],
              regionTo: issue.regionFix ? issue.regionFix.to : null,
              contextSuggestions: issue.contextSuggestions || null,
            });
          }
        } else if (issue.kind === "culture") {
          var cg = cultureGroups.get(issue.value);
          if (cg) {
            cg.count++;
            cg.spans.push([issue.start, issue.end]);
          } else {
            cultureGroups.set(issue.value, { count: 1, start: issue.start, expected: issue.expected, spans: [[issue.start, issue.end]] });
          }
        } else if (issue.kind === "echo" || issue.kind === "obscure") {
          var rg = repeatGroups.get(issue.norm);
          if (!rg) {
            rg = { kind: issue.kind, value: issue.value, count: 0, start: issue.start, distance: issue.distance, spans: [] };
            repeatGroups.set(issue.norm, rg);
          }
          rg.spans.push([issue.start, issue.end]);
          rg.count++;
          if (issue.distance !== undefined) {
            rg.distance = rg.distance === undefined ? issue.distance : Math.min(rg.distance, issue.distance);
          }
        } else if (issue.kind === "doublespace") {
          doubleSpaces++;
          if (firstDoubleSpaceStart === null) firstDoubleSpaceStart = issue.start;
          doubleSpaceSpans.push([issue.start, issue.end]);
        }
      });

      var SECTION_RANK = Object.assign({
        misspelled: 0, unknown: 1, culture: 2, echo: 3, obscure: 4,
        capitalization: 5, punctuation: 6, caps: 7, doublespace: 8,
      }, self.sectionRank(analyzeOpts));
      var rows = [];

      wordGroups.forEach(function (group) {
        rows.push({
          rank: SECTION_RANK[group.classification],
          category: group.classification === "misspelled" ? "spelling" : "names",
          start: group.start,
          spans: group.spans,
          el: wordRow(group.value, group.classification, group.count, group.regionTo, group.contextSuggestions, group.ctxKey, group.spans),
        });
      });

      cultureGroups.forEach(function (group, value) {
        rows.push({
          rank: SECTION_RANK.culture,
          category: "names",
          start: group.start,
          spans: group.spans,
          el: cultureRow(value, group.expected, group.count),
        });
      });

      repeatGroups.forEach(function (group, norm) {
        var label = document.createElement("span");
        label.className = "mcphee-panel-word mcphee-panel-word-" + group.kind;
        label.textContent = group.kind === "echo"
          ? group.value + " \u00d7" + group.count + " \u00b7 " + group.distance + " word" + (group.distance === 1 ? "" : "s") + " apart"
          : group.value + " \u00d7" + group.count + " \u00b7 rare word reused";
        var notRare = group.kind === "obscure"
          ? button("not rare", "mcphee-panel-ignore", function () {
              self.markNotRare(norm);
              afterAction();
            })
          : null;
        var dismiss = button("dismiss", "mcphee-panel-adddict", function () {
          self.ignoreRepeat(norm);
          afterAction();
        });
        var sel = selectButton(function (i) {
          return (i.kind === "echo" || i.kind === "obscure") && i.norm === norm;
        });
        rows.push({
          rank: SECTION_RANK[group.kind],
          category: "repetition",
          start: group.start,
          spans: group.spans,
          el: panelRow([label], notRare, dismiss, sel),
        });
      });

      issues.forEach(function (issue) {
        if (issue.kind === "capitalization") {
          var label = document.createElement("span");
          label.className = "mcphee-panel-word mcphee-panel-word-capitalization";
          label.textContent = issue.value;
          var sameCap = function (i) {
            return i.kind === "capitalization" && i.start === issue.start && i.value === issue.value;
          };
          var capBtn = button("Capitalize", "mcphee-panel-suggestion", function () {
            var current = self.analyze(textarea.value, Object.assign({}, analyzeOpts, { includeFixes: false })).find(sameCap);
            if (current) {
              applyEdits(textarea, [{
                start: current.start,
                end: current.end,
                to: current.value.charAt(0).toUpperCase() + current.value.slice(1),
              }]);
            }
            afterAction();
          });
          var capFixes = document.createElement("span");
          capFixes.className = "mcphee-panel-fixes";
          capFixes.appendChild(capBtn);
          rows.push({
            rank: SECTION_RANK.capitalization,
            category: "caps",
            start: issue.start,
            spans: [[issue.start, issue.end]],
            el: panelRow([label, capFixes], ignoreButton(issue.value), null, selectButton(sameCap)),
          });
        } else if (issue.kind === "punctuation") {
          var ptext = document.createElement("span");
          ptext.textContent = "missing end punctuation";
          var pSel = selectButton(function (i) {
            return i.kind === "punctuation";
          });
          var prow = panelRow([ptext], null, null, pSel);
          prow.classList.add("mcphee-panel-note");
          rows.push({
            rank: SECTION_RANK.punctuation,
            category: "caps",
            start: issue.start,
            spans: [[issue.start, issue.end]],
            el: prow,
          });
        } else if (issue.kind === "caps") {
          var gapIssue = issue.capsKind === "gap";
          var cLabel = textSpan(gapIssue ? visibleSpaces(issue.value) : issue.value,
            "mcphee-panel-word mcphee-panel-word-caps");
          var sameCaps = function (i) {
            return i.kind === "caps" && i.start === issue.start && i.value === issue.value;
          };
          var cFix = button(gapIssue ? visibleSpaces(issue.expected) : issue.expected, "mcphee-panel-suggestion", function () {
            var value = textarea.value;
            var current = self.analyze(value, Object.assign({}, analyzeOpts, { includeFixes: false })).find(sameCaps);
            if (!current) return;
            capsCommit(value.slice(0, current.start) + current.expected + value.slice(current.end));
          });
          var cFixes = document.createElement("span");
          cFixes.className = "mcphee-panel-fixes";
          cFixes.appendChild(cFix);
          rows.push({
            rank: SECTION_RANK.caps,
            category: "caps",
            start: issue.start,
            spans: [[issue.start, issue.end]],
            el: panelRow([cLabel, cFixes], null, null, selectButton(sameCaps)),
          });
        }
      });

      if (doubleSpaces) {
        var slabel = document.createElement("span");
        slabel.className = "mcphee-panel-word mcphee-panel-word-doublespace";
        slabel.textContent = doubleSpaces + " extra-space run" + (doubleSpaces === 1 ? "" : "s");
        var collapseBtn = button("collapse", "mcphee-panel-suggestion", function () {
          var edits = self.analyze(textarea.value, Object.assign({}, analyzeOpts, { includeFixes: false })).filter(function (issue) {
            return issue.kind === "doublespace";
          }).map(function (issue) {
            return { start: issue.start, end: issue.end, to: issue.collapseTo };
          });
          applyEdits(textarea, edits);
          afterAction();
        });
        var sSel = selectButton(function (i) {
          return i.kind === "doublespace";
        });
        rows.push({
          rank: SECTION_RANK.doublespace,
          category: "spaces",
          start: firstDoubleSpaceStart,
          spans: doubleSpaceSpans,
          el: panelRow([slabel, collapseBtn], null, null, sSel),
        });
      }

      rows.sort(function (a, b) { return a.rank - b.rank || a.start - b.start; });

      var catCounts = {};
      rows.forEach(function (r) {
        if (r.category) catCounts[r.category] = (catCounts[r.category] || 0) + 1;
      });
      var presentCats = CATEGORY_ORDER.filter(function (c) { return catCounts[c.id]; });
      if (activeCategory !== "all" && !catCounts[activeCategory]) activeCategory = "all";
      if (presentCats.length >= 2) {
        var filterBar = document.createElement("div");
        filterBar.className = "mcphee-filter-bar";
        var allBtn = button("all (" + rows.length + ")", "mcphee-filter-pill", function () {
          activeCategory = "all";
          render({ fromAction: true });
        });
        if (activeCategory === "all") allBtn.classList.add("mcphee-formality-selected");
        filterBar.appendChild(allBtn);
        presentCats.forEach(function (c) {
          var btn = button(c.label + " (" + catCounts[c.id] + ")", "mcphee-filter-pill", function () {
            activeCategory = activeCategory === c.id ? "all" : c.id;
            render({ fromAction: true });
          });
          if (activeCategory === c.id) btn.classList.add("mcphee-formality-selected");
          filterBar.appendChild(btn);
        });
        container.appendChild(filterBar);
      }

      var visibleRows = activeCategory === "all"
        ? rows
        : rows.filter(function (r) { return r.category === activeCategory; });
      visibleRows.forEach(function (r) {
        wireRow(r);
        container.appendChild(r.el);
      });
      rowMeta = visibleRows;
      lastPanelCaretWord = panelCaretWordKey();

      var dictLine = document.createElement("div");
      dictLine.className = "mcphee-panel-dictcount";
      dictLine.textContent = "personal dictionary: " + self.customWords.size + " words";
      container.appendChild(dictLine);
      if (scroller && scroller.scrollTop !== savedScroll) scroller.scrollTop = savedScroll;
      updateViewport();
      // Never yank the panel scroll away from the row the author just acted on.
      updateCaretRow(!renderMeta.fromAction);
    }

    // ----- scroll/caret linkage -----
    var rowMeta = [];

    function spansVisible(spans, vis) {
      for (var i = 0; i < spans.length; i++) {
        if (vis.has(spans[i][0])) return true;
      }
      return false;
    }

    function updateViewport() {
      if (config.followViewport === false) return;
      if (!config.controller || !config.controller.visibleStarts) return;
      var vis = config.controller.visibleStarts();
      rowMeta.forEach(function (r) {
        r.el.classList.toggle("mcphee-panel-item-offscreen", !spansVisible(r.spans, vis));
      });
    }

    function updateCaretRow(allowScroll) {
      if (config.followCaret === false) return;
      if (document.activeElement !== textarea) return;
      var caret = textarea.selectionStart;
      var best = null;
      var bestDist = Infinity;
      rowMeta.forEach(function (r) {
        r.spans.forEach(function (span) {
          var dist = caret < span[0] ? span[0] - caret
            : caret > span[1] ? caret - span[1] : 0;
          if (dist < bestDist) { bestDist = dist; best = r; }
        });
      });
      var current = bestDist <= 120 ? best : null;
      rowMeta.forEach(function (r) {
        r.el.classList.toggle("mcphee-panel-item-current", r === current);
      });
      if (current && allowScroll !== false) revealRow(current.el);
    }

    function panelScroller() {
      var el = container;
      while (el && el !== document.documentElement && el.scrollHeight <= el.clientHeight) {
        el = el.parentElement;
      }
      return el;
    }

    function revealRow(el) {
      var scroller = panelScroller();
      if (!scroller || scroller === document.documentElement || scroller === document.body) return;
      var overflowY = getComputedStyle(scroller).overflowY;
      if (overflowY !== "auto" && overflowY !== "scroll") return;
      var box = scroller.getBoundingClientRect();
      var r = el.getBoundingClientRect();
      if (r.top < box.top) scroller.scrollTop -= box.top - r.top;
      else if (r.bottom > box.bottom) scroller.scrollTop += Math.min(r.bottom - box.bottom, r.top - box.top);
    }

    var lastPanelCaretWord = "";
    function panelCaretWordKey() {
      var span = wordAtCaret(textarea.value, typingCaret(textarea));
      return span ? span.start + ":" + span.end : "";
    }

    function isContainerVisible() {
      if (!container.isConnected) return false;
      var drawer = typeof container.closest === "function" ? container.closest(".mcphee-drawer") : null;
      if (drawer && !drawer.classList.contains("mcphee-drawer-open")) return false;
      if (typeof container.getClientRects === "function") {
        return container.getClientRects().length > 0;
      }
      return true;
    }

    var debounceTimer = null;
    function onInput() {
      clearTimeout(debounceTimer);
      if (!isContainerVisible()) return;
      debounceTimer = setTimeout(function () {
        if (detached || !isContainerVisible()) return;
        render();
      }, 400);
    }
    var viewportTimer = null;
    function onViewportChange() {
      clearTimeout(viewportTimer);
      if (!isContainerVisible()) return;
      viewportTimer = setTimeout(function () {
        if (detached || !isContainerVisible()) return;
        updateViewport();
      }, 120);
    }
    var caretTimer = null;
    function onCaretMove() {
      clearTimeout(caretTimer);
      if (!isContainerVisible()) return;
      caretTimer = setTimeout(function () {
        if (detached || !isContainerVisible()) return;
        var key = panelCaretWordKey();
        if (key !== lastPanelCaretWord) render();
        else updateCaretRow(true);
      }, 150);
    }
    function onPanelSelectionChange() {
      if (document.activeElement !== textarea) return;
      onCaretMove();
    }
    textarea.addEventListener("input", onInput);
    textarea.addEventListener("scroll", onViewportChange);
    window.addEventListener("scroll", onViewportChange, true);
    textarea.addEventListener("keyup", onCaretMove);
    textarea.addEventListener("click", onCaretMove);
    document.addEventListener("selectionchange", onPanelSelectionChange);
    applyRuleState();
    if (isContainerVisible()) render();

    return {
      refresh: render,
      setFormality: setFormality,
      getFormality: function () { return currentProfile; },
      detach: function () {
        detached = true;
        clearTimeout(debounceTimer);
        clearTimeout(viewportTimer);
        clearTimeout(caretTimer);
        clearTimeout(confirmTimer);
        undoTimers.forEach(function (t) { clearTimeout(t); });
        undoTimers.clear();
        window.removeEventListener("scroll", onViewportChange, true);
        document.removeEventListener("selectionchange", onPanelSelectionChange);
        textarea.removeEventListener("scroll", onViewportChange);
        textarea.removeEventListener("keyup", onCaretMove);
        textarea.removeEventListener("click", onCaretMove);
        textarea.removeEventListener("input", onInput);
        container.classList.remove("mcphee-panel");
        container.innerHTML = "";
      },
    };
  };
