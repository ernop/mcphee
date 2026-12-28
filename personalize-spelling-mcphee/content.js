// personalized-spelling content script (checking, highlighting, and optional
// hard submit-blocking per allowed form).
// Field text is unread until that field has been allowed. Dictionary files
// are fetched only after at least one allowed field exists on this origin.
(function () {
  "use strict";

  if (window.__mcpheeSpellingLoaded) return;
  window.__mcpheeSpellingLoaded = true;

  var api = typeof browser !== "undefined" ? browser : chrome;
  var origin = location.origin;
  var Editable = window.McPheeEditable;

  var checker = null;
  var checkerLoading = null;
  var targets = [];         // [{ field, note, created, guardButton? }]
  var globalEnabled = true;
  var siteEnabled = true;
  var remoteUrl = "";
  var telemetryUrl = "";
  var llmConfig = null;
  var mounts = [];
  var mounting = {};
  var observer = null;
  var observerTimer = null;
  var ui = { mode: "inline", collapsed: {} };
  var posBound = false;
  var posRaf = 0;

  function isActive() {
    return globalEnabled && siteEnabled;
  }

  // Remove orphaned extension UI left on documentElement if Firefox upgraded
  // or reloaded this add-on while the tab stayed open.
  function cleanupOrphanedUi() {
    var stale = document.documentElement.querySelectorAll(
      ":scope > .mcphee-ext-toggle, :scope > .mcphee-ext-dock, :scope > .mcphee-ce-layer, :scope > .mcphee-teach-banner, :scope > .mcphee-guard-toast"
    );
    for (var i = 0; i < stale.length; i++) stale[i].remove();
  }
  cleanupOrphanedUi();

  var EDITABLE_SEL = 'textarea, input[type="text"], input[type="search"], input[type="email"], input[type="url"], input:not([type]), [contenteditable="true"], [contenteditable=""], [contenteditable="plaintext-only"], [role="textbox"]';
  var BUTTONISH_SEL = 'button, input[type="submit"], input[type="button"], [role="button"], a';

  // Exclusions for web prose derived directly from McPhee's canonical spec
  // (explicit URLs, www domains, plausible web domains, emails, @handles, #hashtags).
  var WEB_EXCLUDES = typeof McPhee.webExclusions === "function"
    ? McPhee.webExclusions()
    : [];

  // In-memory cache synchronized cleanly with browser.storage.local so Checker
  // uses a genuine storage adapter without dummy localStorage keys or monkey-patching.
  var extStoreCache = {};
  var pendingSelfWrites = {};
  var EXT_STORE_KEYS = {
    mcphee_dict: true,
    mcphee_ignored: true,
    mcphee_notrare: true,
    mcphee_personal_typos: true,
    mcphee_repeat_exempt: true,
    mcphee_snippets: true,
    mcphee_sync_queue: true,
    mcphee_sync_seeded: true,
  };

  function makeExtensionStorageAdapter() {
    return {
      load: function (key, fallback) {
        return Object.prototype.hasOwnProperty.call(extStoreCache, key)
          ? extStoreCache[key]
          : fallback;
      },
      save: function (key, value) {
        extStoreCache[key] = value;
        pendingSelfWrites[key] = (pendingSelfWrites[key] || 0) + 1;
        var patch = {};
        patch[key] = value;
        api.storage.local.set(patch).catch(function () {
          pendingSelfWrites[key] = Math.max(0, (pendingSelfWrites[key] || 1) - 1);
        });
        return true;
      },
    };
  }

  function normalizeUi(raw) {
    var next = raw && typeof raw === "object" ? raw : {};
    return {
      mode: next.mode === "drawer" ? "drawer" : "inline",
      collapsed: next.collapsed && typeof next.collapsed === "object" ? next.collapsed : {},
    };
  }

  function normalizeLlmConfig(raw) {
    if (!raw || typeof raw !== "object") return null;
    var url = typeof raw.endpointUrl === "string" ? raw.endpointUrl.trim() : "";
    var model = typeof raw.model === "string" ? raw.model.trim() : "";
    if (!url || !model) return null;
    return {
      endpointUrl: url,
      model: model,
      wireFormat: typeof raw.wireFormat === "string" && raw.wireFormat.trim() ? raw.wireFormat.trim() : "ollama_chat",
      apiKey: typeof raw.apiKey === "string" ? raw.apiKey.trim() : "",
    };
  }

  function makeContextualSynonymsHandler() {
    if (!llmConfig) return null;
    return function (req) {
      return api.runtime.sendMessage({
        type: "mcphee-contextual-synonyms",
        config: llmConfig,
        request: req,
      }).then(function (res) {
        if (!res || !res.ok) {
          throw new Error((res && res.error) || "Contextual AI synonym request failed.");
        }
        return { content: res.content, model: res.model || "" };
      });
    };
  }

  function loadState() {
    return api.storage.local.get([
      "mcphee_spelling_targets",
      "mcphee_spelling_enabled",
      "mcphee_spelling_disabled_origins",
      "mcphee_spelling_ui",
      "mcphee_remote_url",
      "mcphee_telemetry_url",
      "mcphee_llm_config",
    ]).then(function (data) {
      var all = data.mcphee_spelling_targets || {};
      targets = all[origin] || [];
      globalEnabled = data.mcphee_spelling_enabled !== false;
      var disabledOrigins = data.mcphee_spelling_disabled_origins || {};
      siteEnabled = !disabledOrigins[origin];
      ui = normalizeUi((data.mcphee_spelling_ui || {})[origin]);
      remoteUrl = typeof data.mcphee_remote_url === "string" ? data.mcphee_remote_url.trim() : "";
      telemetryUrl = typeof data.mcphee_telemetry_url === "string" ? data.mcphee_telemetry_url.trim() : "";
      llmConfig = normalizeLlmConfig(data.mcphee_llm_config);
      if (checker && typeof checker.setContextualSynonymsHandler === "function") {
        checker.setContextualSynonymsHandler(makeContextualSynonymsHandler());
      }
      return syncMounts();
    });
  }

  function saveUi() {
    return api.storage.local.get("mcphee_spelling_ui").then(function (data) {
      var all = data.mcphee_spelling_ui || {};
      all[origin] = ui;
      return api.storage.local.set({ mcphee_spelling_ui: all });
    });
  }

  function saveTargets() {
    return api.storage.local.get("mcphee_spelling_targets").then(function (data) {
      var all = data.mcphee_spelling_targets || {};
      if (targets.length) all[origin] = targets;
      else delete all[origin];
      return api.storage.local.set({ mcphee_spelling_targets: all });
    });
  }

  function ensureChecker() {
    if (checker) return Promise.resolve(checker);
    if (checkerLoading) return checkerLoading;
    checkerLoading = api.storage.local.get(Object.keys(EXT_STORE_KEYS)).then(function (stored) {
      stored = stored || {};
      Object.keys(EXT_STORE_KEYS).forEach(function (k) {
        if (Object.prototype.hasOwnProperty.call(stored, k)) extStoreCache[k] = stored[k];
      });
      var createOpts = {
        wasmUrl: api.runtime.getURL("mcphee_core.wasm"),
        affUrl: api.runtime.getURL("vendor/typo/en_US.aff"),
        dicUrl: api.runtime.getURL("vendor/typo/en_US.dic"),
        affUrl2026: api.runtime.getURL("vendor/typo/en_US_2026.aff"),
        dicUrl2026: api.runtime.getURL("vendor/typo/en_US_2026.dic"),
        freqUrl: api.runtime.getURL("vendor/wordfreq/en-30k.txt"),
        bigramUrl: api.runtime.getURL("vendor/wordfreq/en-bigrams.txt"),
        namesUrl: api.runtime.getURL("vendor/names/common-names-en.txt"),
        originsUrl: api.runtime.getURL("vendor/etymology/en-origins.txt"),
        thesaurusUrl: api.runtime.getURL("vendor/etymology/en-thesaurus.txt"),
        contextualSynonyms: makeContextualSynonymsHandler(),
        profile: "standard",
        modality: "web_extension",
        storage: makeExtensionStorageAdapter(),
        customDictStorageKey: "mcphee_dict",
        ignoreStorageKey: "mcphee_ignored",
        notRareStorageKey: "mcphee_notrare",
        personalTyposStorageKey: "mcphee_personal_typos",
        repeatExemptStorageKey: "mcphee_repeat_exempt",
        snippetsStorageKey: "mcphee_snippets",
        exclude: WEB_EXCLUDES,
        autoSync: false,
        onTelemetry: function (ev) {
          if (!telemetryUrl || !ev) return;
          api.runtime.sendMessage({
            type: "mcphee-telemetry-event",
            url: telemetryUrl,
            event: Object.assign({ source: "mcphee-extension", page_origin: origin }, ev),
          }).catch(function () {});
        },
      };
      if (remoteUrl) {
        createOpts.remote = {
          url: remoteUrl,
          credentials: "include",
          queueStorageKey: "mcphee_sync_queue",
          seededStorageKey: "mcphee_sync_seeded",
          onSync: function () {
            if (!checker) return;
            mounts.forEach(function (m) { if (m.refresh) m.refresh(); });
          },
        };
      }
      return McPhee.create(createOpts);
    }).then(function (created) {
      checker = created;
      if (checker.remote) checker.syncRemote();
      return checker;
    }).catch(function (err) {
      checkerLoading = null;
      throw err;
    });
    return checkerLoading;
  }

  // ---------- mounts and positioning ----------

  function positionAllNow() {
    posRaf = 0;
    mounts.forEach(function (m) { if (m.position) m.position(); });
  }

  function positionAll() {
    if (posRaf) return;
    posRaf = requestAnimationFrame(positionAllNow);
  }

  function bindPosition() {
    if (posBound) return;
    posBound = true;
    window.addEventListener("scroll", positionAll, { capture: true, passive: true });
    window.addEventListener("resize", positionAll, { passive: true });
  }

  function unbindPositionIfIdle() {
    if (!posBound || mounts.length) return;
    posBound = false;
    if (posRaf) {
      cancelAnimationFrame(posRaf);
      posRaf = 0;
    }
    window.removeEventListener("scroll", positionAll, true);
    window.removeEventListener("resize", positionAll);
  }

  function detachAll() {
    mounts.slice().forEach(function (m) { m.detach(); });
    mounts = [];
    removeToast();
    unbindPositionIfIdle();
  }

  function findMounted(selector) {
    for (var i = 0; i < mounts.length; i++) {
      if (mounts[i].selector === selector) return mounts[i];
    }
    return null;
  }

  function findMountedEl(el) {
    for (var i = 0; i < mounts.length; i++) {
      if (mounts[i].el === el) return mounts[i];
    }
    return null;
  }

  function isVisibleElement(el) {
    if (!el || !el.isConnected) return false;
    var r = el.getBoundingClientRect();
    return r.width >= 2 && r.height >= 2;
  }

  function queryBestField(selector) {
    var raw;
    try { raw = document.querySelectorAll(selector); } catch (err) { return null; }
    if (!raw.length) return null;
    var list = [];
    for (var i = 0; i < raw.length; i++) {
      if (Editable.isEditableRoot(raw[i])) list.push(raw[i]);
    }
    if (!list.length) return null;
    if (list.length === 1) return list[0];
    var active = document.activeElement;
    for (i = 0; i < list.length; i++) {
      if (list[i] === active || (list[i].contains && list[i].contains(active))) {
        return list[i];
      }
    }
    for (i = 0; i < list.length; i++) {
      if (isVisibleElement(list[i])) return list[i];
    }
    return list[0];
  }

  function mountField(el, selector) {
    var existing = findMounted(selector);
    if (existing && existing.el === el) return;
    if (mounting[selector]) return;
    if (existing) existing.detach();
    mounting[selector] = true;
    try {
      mountFieldBody(el, selector);
    } finally {
      delete mounting[selector];
    }
  }

  function applyAllChrome() {
    mounts.forEach(function (m) { if (m.applyChrome) m.applyChrome(); });
  }

  function mountFieldBody(el, selector) {
    var textareaLike = Editable.isTextareaLike(el);
    var field = textareaLike ? el : Editable.adapt(el);
    var controller = textareaLike
      ? checker.attach(field, { profile: "standard", deferInitialRefresh: true })
      : Editable.attachRangeOverlay(field, checker, { profile: "standard", deferInitialRefresh: true });

    var toggle = document.createElement("button");
    toggle.type = "button";
    toggle.className = "mcphee-ext-toggle";

    var panelWrap = document.createElement("div");
    panelWrap.className = "mcphee-ext-dock";

    var chrome = document.createElement("div");
    chrome.className = "mcphee-dock-bar";
    var modeBtn = document.createElement("button");
    modeBtn.type = "button";
    modeBtn.className = "mcphee-panel-btn mcphee-dock-modebtn";
    chrome.appendChild(modeBtn);
    panelWrap.appendChild(chrome);

    var panelContainer = document.createElement("div");
    panelWrap.appendChild(panelContainer);

    document.documentElement.appendChild(toggle);
    document.documentElement.appendChild(panelWrap);

    var panel = checker.attachPanel({
      textarea: field,
      container: panelContainer,
      controller: controller,
      profile: "standard",
    });

    function isCollapsed() {
      return !!ui.collapsed[selector];
    }

    function position() {
      if (!field.isConnected) return;
      var r = field.getBoundingClientRect();
      var off = r.width < 2 || r.height < 2 || r.bottom < 0 || r.top > window.innerHeight;
      toggle.style.visibility = off ? "hidden" : "visible";
      toggle.style.left = Math.min(window.innerWidth - 26, Math.max(0, r.right + 4)) + "px";
      toggle.style.top = Math.min(window.innerHeight - 26, Math.max(0, r.top)) + "px";
      if (off || isCollapsed() || ui.mode !== "inline") return;
      var gap = 28;
      var availRight = window.innerWidth - r.right - gap - 8;
      var availLeft = r.left - gap - 8;
      var minSide = 280;
      var maxW = 430;
      if (availRight >= minSide || availLeft >= minSide) {
        var onRight = availRight >= availLeft;
        var w = Math.min(maxW, Math.floor(onRight ? availRight : availLeft));
        var left = onRight ? r.right + gap : r.left - gap - w;
        panelWrap.style.left = left + "px";
        panelWrap.style.top = Math.max(8, Math.min(r.top, window.innerHeight - 80)) + "px";
        panelWrap.style.height = Math.min(Math.max(r.height, 260), window.innerHeight - 16) + "px";
        panelWrap.style.width = w + "px";
      } else {
        var belowTop = r.bottom + 56;
        var belowRoom = window.innerHeight - belowTop - 8;
        var wBelow = Math.min(Math.max(r.width, 340), maxW, window.innerWidth - 16);
        var leftBelow = Math.max(8, Math.min(r.left, window.innerWidth - wBelow - 8));
        panelWrap.style.left = leftBelow + "px";
        panelWrap.style.width = wBelow + "px";
        if (belowRoom >= 160) {
          panelWrap.style.top = belowTop + "px";
          panelWrap.style.height = Math.min(320, belowRoom) + "px";
        } else {
          var hAbove = Math.min(300, Math.max(140, r.top - 16));
          panelWrap.style.top = Math.max(8, r.top - hAbove - 8) + "px";
          panelWrap.style.height = hAbove + "px";
        }
      }
    }

    function applyChrome() {
      var open = !isCollapsed();
      toggle.textContent = open ? "\u2212" : "+";
      modeBtn.textContent = ui.mode === "inline" ? "\u21e5 side drawer" : "\u21e4 dock inline";
      panelWrap.className = "mcphee-ext-dock";
      panelWrap.style.left = "";
      panelWrap.style.top = "";
      panelWrap.style.height = "";
      panelWrap.style.width = "";
      if (ui.mode === "drawer") {
        panelWrap.classList.add("mcphee-drawer");
        if (open) panelWrap.classList.add("mcphee-drawer-open");
      } else if (open) {
        panelWrap.classList.add("mcphee-ext-dock-open");
      }
      position();
      if (open) panel.refresh();
    }

    toggle.addEventListener("click", function (ev) {
      ev.preventDefault();
      ev.stopPropagation();
      var willOpen = isCollapsed();
      if (willOpen && ui.mode === "drawer") {
        mounts.forEach(function (m) {
          if (m.selector !== selector) ui.collapsed[m.selector] = true;
        });
      }
      ui.collapsed[selector] = !willOpen;
      saveUi();
      applyAllChrome();
    });

    modeBtn.addEventListener("click", function () {
      ui.mode = ui.mode === "inline" ? "drawer" : "inline";
      saveUi();
      applyAllChrome();
    });

    bindPosition();
    applyChrome();

    var resizeObserver = new ResizeObserver(position);
    resizeObserver.observe(field);

    var mount = {
      selector: selector,
      el: el,
      position: position,
      applyChrome: applyChrome,
      refresh: function () {
        controller.refresh(true);
        panel.refresh();
      },
      detach: function () {
        resizeObserver.disconnect();
        panel.detach();
        controller.detach();
        toggle.remove();
        panelWrap.remove();
        mounts = mounts.filter(function (m) { return m !== mount; });
        unbindPositionIfIdle();
      },
    };
    mounts.push(mount);
  }

  function hasActiveTargetInDom() {
    for (var i = 0; i < targets.length; i++) {
      var rule = targets[i];
      if (queryBestField(rule.field)) return true;
      if (rule.guardButton) {
        try {
          if (document.querySelector(rule.guardButton)) return true;
        } catch (err) { /* ignore malformed saved selector */ }
      }
    }
    return false;
  }

  function reconcileMounts() {
    if (!isActive() || !targets.length) {
      detachAll();
      return;
    }
    mounts.slice().forEach(function (m) {
      var still = targets.some(function (t) { return t.field === m.selector; });
      if (!still || !m.el || !m.el.isConnected || !Editable.isEditableRoot(m.el)) m.detach();
    });
    var claimed = new Set();
    targets.forEach(function (rule) {
      var el = queryBestField(rule.field);
      var mounted = findMounted(rule.field);
      if (!el || !el.isConnected || claimed.has(el)) {
        if (mounted) mounted.detach();
        return;
      }
      claimed.add(el);
      if (mounted && mounted.el === el) return;
      var other = findMountedEl(el);
      if (other && other.selector !== rule.field) other.detach();
      mountField(el, rule.field);
    });
    if (bannerEl && mounts.length && teach.justAllowed) {
      teach.justAllowed = false;
      banner("Allowed — personalized-spelling will check this form.");
      setTimeout(removeBanner, 3000);
    }
  }

  function syncMounts() {
    if (!isActive() || !targets.length) {
      detachAll();
      return Promise.resolve();
    }
    if (checker) {
      reconcileMounts();
      return Promise.resolve();
    }
    if (!hasActiveTargetInDom()) {
      detachAll();
      return Promise.resolve();
    }
    return ensureChecker().then(function () {
      if (!isActive()) return;
      reconcileMounts();
    }).catch(function (err) {
      console.error("personalized-spelling:", err);
      banner("personalized-spelling could not start on this form.");
    });
  }

  function isOwnUiNode(node) {
    var cur = node && node.nodeType === 1 ? node : (node && node.parentElement);
    while (cur && cur !== document.documentElement) {
      var cls = cur.classList;
      if (cls && (cls.contains("mcphee-ce-layer")
        || cls.contains("mcphee-ext-dock")
        || cls.contains("mcphee-ext-toggle")
        || cls.contains("mcphee-teach-banner")
        || cls.contains("mcphee-guard-toast")
        || cls.contains("mcphee-chooser"))) {
        return true;
      }
      cur = cur.parentElement;
    }
    return false;
  }

  function isInsideMountedField(node) {
    if (!mounts.length) return false;
    for (var i = 0; i < mounts.length; i++) {
      var el = mounts[i].el;
      if (el && (node === el || (el.contains && el.contains(node)))) return true;
    }
    return false;
  }

  function mutationMayAffectTargets(records) {
    for (var i = 0; i < records.length; i++) {
      var rec = records[i];
      if (rec.type === "attributes") {
        if (rec.target && rec.target.nodeType === 1 && !isOwnUiNode(rec.target)) {
          return true;
        }
        continue;
      }
      if (!rec.addedNodes.length && !rec.removedNodes.length) continue;
      if (isOwnUiNode(rec.target) || isInsideMountedField(rec.target)) continue;
      for (var j = 0; j < rec.addedNodes.length; j++) {
        if (rec.addedNodes[j].nodeType === 1 && !isOwnUiNode(rec.addedNodes[j])) return true;
      }
      for (var k = 0; k < rec.removedNodes.length; k++) {
        if (rec.removedNodes[k].nodeType === 1 && !isOwnUiNode(rec.removedNodes[k])) return true;
      }
    }
    return false;
  }

  function watchDom() {
    if (observer || !isActive() || !targets.length) return;
    observer = new MutationObserver(function (records) {
      if (!targets.length || !isActive()) return;
      // Immediately detach if an active mounted field becomes ineligible (e.g. type="password").
      for (var i = 0; i < records.length; i++) {
        if (records[i].type === "attributes") {
          var m = findMountedEl(records[i].target);
          if (m && !Editable.isEditableRoot(m.el)) {
            m.detach();
          }
        }
      }
      if (observerTimer) return;
      if (!mutationMayAffectTargets(records)) return;
      observerTimer = setTimeout(function () {
        observerTimer = null;
        if (targets.length && isActive()) syncMounts();
      }, 250);
    });
    observer.observe(document.body || document.documentElement, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ["type", "contenteditable"],
    });
  }

  function unwatchDom() {
    if (observerTimer) {
      clearTimeout(observerTimer);
      observerTimer = null;
    }
    if (observer) {
      observer.disconnect();
      observer = null;
    }
  }

  function syncDomWatcher() {
    if (isActive() && targets.length) watchDom();
    else unwatchDom();
  }

  // ---------- hard-blocking submit guard (per allowed form) ----------

  function rawFieldText(field) {
    if (!field || !Editable.isEditableRoot(field)) return "";
    if (Editable.isTextareaLike(field)) return field.value || "";
    return Editable.serialize(field).text;
  }

  function commonAncestorDepth(a, b) {
    var ancestors = new Set();
    var node = a;
    while (node) { ancestors.add(node); node = node.parentElement; }
    var depth = 0;
    node = b;
    while (node) {
      if (ancestors.has(node)) {
        var fromRoot = 0;
        var p = node;
        while (p) { fromRoot++; p = p.parentElement; }
        return fromRoot;
      }
      depth++;
      node = node.parentElement;
    }
    return -1;
  }

  // Picks the matching editable closest to the clicked submit button (same
  // form/dialog), preferring visible non-empty boxes so a hidden timeline
  // composer can never shadow an open reply modal.
  function resolveGuardedField(selector, anchorEl) {
    var raw;
    try { raw = document.querySelectorAll(selector); }
    catch (err) { return null; }
    var list = [];
    for (var i = 0; i < raw.length; i++) {
      if (Editable.isEditableRoot(raw[i])) list.push(raw[i]);
    }
    if (!list.length) return null;
    if (list.length === 1) return list[0];
    var visible = list.filter(isVisibleElement);
    var pool = visible.length ? visible : list;
    if (anchorEl) {
      var best = null;
      var bestDepth = -1;
      pool.forEach(function (el) {
        var d = commonAncestorDepth(el, anchorEl);
        if (d > bestDepth) { bestDepth = d; best = el; }
      });
      if (best) return best;
    }
    var nonEmpty = pool.find(function (el) { return rawFieldText(el).trim().length > 0; });
    return nonEmpty || pool[0];
  }

  function blockEvent(event) {
    event.preventDefault();
    event.stopImmediatePropagation();
    event.stopPropagation();
  }

  function guardMisspellings(text) {
    return checker.analyze(text, { profile: "casual", includeFixes: false }).filter(function (issue) {
      return issue.classification === "misspelled";
    });
  }

  // Hard block with no override or escape hatch. Fails closed while the
  // dictionary is still parsing, if the guarded field cannot be resolved, or if analysis throws.
  function checkGuard(rule, event, fieldOverride) {
    if (!checker) {
      ensureChecker();
      blockEvent(event);
      showLoadingToast();
      return true;
    }
    try {
      var field = fieldOverride || resolveGuardedField(rule.field, event.target);
      if (!field) {
        blockEvent(event);
        showGuardMessageToast("personalized-spelling blocked this — guarded text box could not be verified.");
        return true;
      }
      var text = rawFieldText(field);
      if (!text.trim()) return false;
      var issues = guardMisspellings(text);
      if (!issues.length) return false;
      blockEvent(event);
      showGuardToast(issues);
      return true;
    } catch (err) {
      blockEvent(event);
      showGuardMessageToast("personalized-spelling blocked this — spelling check failed: " + (err && err.message ? err.message : String(err)));
      return true;
    }
  }

  var toastEl = null;
  var toastTimer = null;

  function removeToast() {
    if (toastTimer) { clearTimeout(toastTimer); toastTimer = null; }
    if (toastEl) { toastEl.remove(); toastEl = null; }
  }

  function showGuardToast(issues) {
    removeToast();
    var seen = new Set();
    var words = [];
    issues.forEach(function (issue) {
      var w = issue.value.toLowerCase();
      if (!seen.has(w)) { seen.add(w); words.push(issue.value); }
    });

    toastEl = document.createElement("div");
    toastEl.className = "mcphee-guard-toast";

    var head = document.createElement("div");
    head.className = "mcphee-guard-toast-head";
    head.textContent = "personalized-spelling blocked this — " + words.length
      + " misspelled word" + (words.length === 1 ? "" : "s");
    toastEl.appendChild(head);

    words.slice(0, 8).forEach(function (word) {
      var row = document.createElement("div");
      row.className = "mcphee-guard-toast-row";
      var name = document.createElement("span");
      name.className = "mcphee-guard-toast-word";
      name.textContent = word;
      var add = document.createElement("button");
      add.type = "button";
      add.className = "mcphee-guard-toast-btn";
      add.textContent = "+ dict";
      add.addEventListener("click", function (ev) {
        ev.stopPropagation();
        checker.addCustomWord(word);
        row.remove();
        mounts.forEach(function (m) { if (m.refresh) m.refresh(); });
      });
      row.append(name, add);
      toastEl.appendChild(row);
    });

    var foot = document.createElement("div");
    foot.className = "mcphee-guard-toast-foot";
    foot.textContent = "Fix them or add to dictionary — the button stays blocked until the text is clean.";
    toastEl.appendChild(foot);

    document.documentElement.appendChild(toastEl);
    toastTimer = setTimeout(removeToast, 8000);
  }

  function showLoadingToast() {
    showGuardMessageToast("personalized-spelling dictionary is still loading — try again in a second.");
  }

  function showGuardMessageToast(msg) {
    removeToast();
    toastEl = document.createElement("div");
    toastEl.className = "mcphee-guard-toast mcphee-guard-toast-loading";
    toastEl.textContent = msg;
    document.documentElement.appendChild(toastEl);
    toastTimer = setTimeout(removeToast, 4000);
  }

  // ---------- teaching (allow form, or teach submit guard for an allowed form) ----------

  var teach = { active: false, mode: null, targetIndex: -1, hovered: null, justAllowed: false };
  var bannerEl = null;

  function banner(text) {
    if (!bannerEl) {
      bannerEl = document.createElement("div");
      bannerEl.className = "mcphee-teach-banner";
      document.documentElement.appendChild(bannerEl);
    }
    bannerEl.textContent = text;
  }

  function removeBanner() {
    if (bannerEl) { bannerEl.remove(); bannerEl = null; }
  }

  function startTeachForm() {
    teach = { active: true, mode: "form", targetIndex: -1, hovered: null, justAllowed: false };
    banner("Click the form input personalized-spelling may see (Esc cancels)");
    document.addEventListener("mouseover", onTeachHover, true);
  }

  function startTeachGuard(index) {
    if (index < 0 || index >= targets.length) return;
    teach = { active: true, mode: "guard", targetIndex: index, hovered: null, justAllowed: false };
    banner("Click the submit / post button to block when this form has misspellings (Esc cancels)");
    document.addEventListener("mouseover", onTeachHover, true);
  }

  function endTeach(message) {
    clearHover();
    document.removeEventListener("mouseover", onTeachHover, true);
    teach.active = false;
    teach.mode = null;
    teach.targetIndex = -1;
    if (message) {
      banner(message);
      setTimeout(removeBanner, 3000);
    } else {
      removeBanner();
    }
  }

  function onTeachHover(event) {
    clearHover();
    var el = event.target;
    if (!el || el === bannerEl) return;
    teach.hovered = el;
    el.classList.add("mcphee-teach-hover");
  }

  function clearHover() {
    if (teach.hovered) {
      teach.hovered.classList.remove("mcphee-teach-hover");
      teach.hovered = null;
    }
  }

  function onTeachClick(event) {
    event.preventDefault();
    event.stopImmediatePropagation();
    event.stopPropagation();
    clearHover();

    if (teach.mode === "guard") {
      var target = targets[teach.targetIndex];
      if (!target) { endTeach("Cancelled."); return; }
      var button = (event.target && event.target.closest && event.target.closest(BUTTONISH_SEL)) || event.target;
      target.guardButton = selectorFor(button, "guard");
      saveTargets();
      ensureChecker();
      endTeach("Submit guard saved — this button now refuses misspelled text.");
      return;
    }

    var field = event.target && event.target.closest && event.target.closest(EDITABLE_SEL);
    if (!field || !Editable.isEditableRoot(field)) {
      banner("That doesn't look like a form input — click the box you write in (Esc cancels)");
      return;
    }
    var selector = selectorFor(field, "field");
    var already = targets.some(function (t) { return t.field === selector; });
    if (!already) {
      targets.push({
        field: selector,
        note: (document.title || origin).slice(0, 60),
        created: Date.now(),
      });
      saveTargets();
    }
    endTeach(null);
    if (!isActive()) {
      banner(!siteEnabled
        ? "Allowed — personalized-spelling is paused on this site."
        : "Allowed — personalized-spelling is currently disabled.");
      setTimeout(removeBanner, 3000);
      return;
    }
    teach.justAllowed = true;
    banner("Allowed — loading personalized-spelling…");
    syncDomWatcher();
    syncMounts();
  }

  function editableDiscriminator(el) {
    var tag = el.tagName.toLowerCase();
    if (tag === "textarea" || tag === "input") return "";
    var ce = el.getAttribute("contenteditable");
    if (ce === "true" || ce === "" || ce === "plaintext-only") {
      return '[contenteditable="' + cssEscape(ce) + '"]';
    }
    if (el.getAttribute("role") === "textbox") return '[role="textbox"]';
    return "[contenteditable]";
  }

  function escapeIdent(value) {
    if (typeof CSS !== "undefined" && typeof CSS.escape === "function") {
      return CSS.escape(String(value));
    }
    return cssEscape(value);
  }

  function semanticCandidates(el, isField) {
    var candidates = [];
    var tag = el.tagName.toLowerCase();
    var disc = isField ? editableDiscriminator(el) : "";
    if (el.getAttribute("data-testid")) {
      var tid = '[data-testid="' + cssEscape(el.getAttribute("data-testid")) + '"]';
      candidates.push(tid);
      if (disc) candidates.push(tid + disc);
    }
    if (el.id) candidates.push("#" + escapeIdent(el.id));
    if (el.getAttribute("name")) candidates.push(tag + '[name="' + cssEscape(el.getAttribute("name")) + '"]');
    if (el.getAttribute("aria-label")) candidates.push(tag + '[aria-label="' + cssEscape(el.getAttribute("aria-label")) + '"]' + disc);
    if (el.getAttribute("placeholder")) candidates.push(tag + '[placeholder="' + cssEscape(el.getAttribute("placeholder")) + '"]' + disc);
    return candidates;
  }

  function matchesOnlyEditableRoots(selector, el) {
    try {
      var found = document.querySelectorAll(selector);
      if (!found.length) return false;
      var containsEl = false;
      for (var i = 0; i < found.length; i++) {
        if (!Editable.isEditableRoot(found[i])) return false;
        if (found[i] === el) containsEl = true;
      }
      return containsEl;
    } catch (e) {
      return false;
    }
  }

  function matchesElementSet(selector, el) {
    try {
      var found = document.querySelectorAll(selector);
      if (!found.length) return false;
      for (var i = 0; i < found.length; i++) {
        if (found[i] === el) return true;
      }
      return false;
    } catch (e) {
      return false;
    }
  }

  function selectorFor(el, kind) {
    var isField = kind !== "guard";
    var candidates = semanticCandidates(el, isField);
    for (var i = 0; i < candidates.length; i++) {
      if (matchesUniquely(candidates[i], el)) return candidates[i];
    }
    // Keep a semantic selector when multiple instances of the same widget are
    // open simultaneously (such as timeline + reply composers) instead of
    // degrading to a brittle structural div chain.
    for (i = 0; i < candidates.length; i++) {
      if (isField ? matchesOnlyEditableRoots(candidates[i], el) : matchesElementSet(candidates[i], el)) {
        return candidates[i];
      }
    }
    return structuralPath(el, isField);
  }

  function cssEscape(value) {
    return String(value).replace(/["\\]/g, "\\$&");
  }

  function matchesUniquely(selector, el) {
    try {
      var found = document.querySelectorAll(selector);
      return found.length === 1 && found[0] === el;
    } catch (e) {
      return false;
    }
  }

  function anchorSelectorFor(node) {
    if (!node || node.nodeType !== 1) return null;
    if (node === document.body) return "body";
    if (node.id) {
      var byId = "#" + escapeIdent(node.id);
      if (matchesUniquely(byId, node)) return byId;
    }
    var testid = node.getAttribute("data-testid");
    if (testid) {
      var byTid = '[data-testid="' + cssEscape(testid) + '"]';
      if (matchesUniquely(byTid, node)) return byTid;
    }
    return null;
  }

  function structuralPath(el, isField) {
    var parts = [];
    var node = el;
    var leafDisc = isField
      ? editableDiscriminator(el)
      : (el.getAttribute("role") === "button" && el.tagName.toLowerCase() !== "button" ? '[role="button"]' : "");
    while (node && node.nodeType === 1) {
      if (node !== el) {
        var anchor = anchorSelectorFor(node);
        if (anchor) {
          parts.unshift(anchor);
          break;
        }
      }
      var tag = node.tagName.toLowerCase();
      var index = 1;
      var sib = node;
      while ((sib = sib.previousElementSibling)) {
        if (sib.tagName === node.tagName) index++;
      }
      var seg = tag + ":nth-of-type(" + index + ")";
      if (node === el && leafDisc) seg += leafDisc;
      parts.unshift(seg);
      if (node === document.body) break;
      node = node.parentElement;
    }
    return parts.join(" > ");
  }

  function onClick(event) {
    if (teach.active) { onTeachClick(event); return; }
    if (!isActive() || !targets.length) return;
    if (!event.target || !event.target.closest) return;
    for (var i = 0; i < targets.length; i++) {
      var rule = targets[i];
      if (!rule.guardButton) continue;
      if (event.target.closest(rule.guardButton)) {
        if (checkGuard(rule, event, null)) return;
      }
    }
  }

  function onKeydown(event) {
    if (teach.active) {
      if (event.key === "Escape") endTeach("Cancelled.");
      return;
    }
    if (!isActive() || !targets.length) return;
    if (event.key !== "Enter" || !(event.ctrlKey || event.metaKey)) return;
    if (!event.target || !event.target.closest) return;
    for (var i = 0; i < targets.length; i++) {
      var rule = targets[i];
      if (!rule.guardButton) continue;
      var field = event.target.closest(rule.field);
      if (field && Editable.isEditableRoot(field)) {
        if (checkGuard(rule, event, field)) return;
      }
    }
  }

  function onSubmit(event) {
    if (teach.active) return;
    if (!isActive() || !targets.length) return;
    var form = event.target;
    if (!form || !form.querySelector) return;
    for (var i = 0; i < targets.length; i++) {
      var rule = targets[i];
      if (!rule.guardButton) continue;
      var inForm = null;
      try {
        var matchedField = form.querySelector(rule.field);
        if (matchedField && Editable.isEditableRoot(matchedField)) inForm = matchedField;
      } catch (err) { /* invalid saved selector handled by checkGuard fail-closed */ }
      var hasGuardBtn = false;
      try { hasGuardBtn = !!form.querySelector(rule.guardButton); } catch (err) { /* ignore */ }
      if (inForm || hasGuardBtn) {
        if (checkGuard(rule, event, inForm)) return;
      }
    }
  }

  // ---------- messages and storage listeners ----------

  function targetStatuses() {
    var claimed = new Set();
    return targets.map(function (rule) {
      var el = queryBestField(rule.field);
      var matched = !!(el && el.isConnected);
      var duplicate = matched && claimed.has(el);
      if (matched) claimed.add(el);
      var mounted = findMounted(rule.field);
      return {
        field: rule.field,
        note: rule.note,
        created: rule.created,
        guardButton: rule.guardButton,
        matched: matched,
        duplicate: duplicate,
        mounted: !!(mounted && mounted.el && mounted.el.isConnected),
      };
    });
  }

  function stateSnapshot() {
    return {
      origin: origin,
      targets: targetStatuses(),
      enabled: globalEnabled,
      siteEnabled: siteEnabled,
    };
  }

  api.runtime.onMessage.addListener(function (message, sender, sendResponse) {
    if (!message) return false;
    if (message.type === "mcphee-spelling-ping") {
      sendResponse({ ok: true });
    } else if (message.type === "mcphee-spelling-teach") {
      startTeachForm();
      sendResponse({ ok: true });
    } else if (message.type === "mcphee-spelling-teach-guard") {
      startTeachGuard(message.index);
      sendResponse({ ok: true });
    } else if (message.type === "mcphee-spelling-remove-guard") {
      if (targets[message.index]) delete targets[message.index].guardButton;
      saveTargets().then(function () {
        sendResponse(Object.assign({ ok: true }, stateSnapshot()));
      });
      return true;
    } else if (message.type === "mcphee-spelling-state") {
      sendResponse(stateSnapshot());
    } else if (message.type === "mcphee-spelling-reload-state") {
      loadState().then(function () {
        syncDomWatcher();
        sendResponse(stateSnapshot());
      });
      return true;
    } else if (message.type === "mcphee-spelling-remove") {
      targets.splice(message.index, 1);
      saveTargets().then(function () {
        syncDomWatcher();
        syncMounts();
        sendResponse(Object.assign({ ok: true }, stateSnapshot()));
      });
      return true;
    }
    return false;
  });

  api.storage.onChanged.addListener(function (changes, area) {
    if (area !== "local") return;
    if (changes.mcphee_spelling_enabled) {
      globalEnabled = changes.mcphee_spelling_enabled.newValue !== false;
      syncDomWatcher();
      syncMounts();
    }
    if (changes.mcphee_spelling_disabled_origins) {
      var disabledOrigins = changes.mcphee_spelling_disabled_origins.newValue || {};
      siteEnabled = !disabledOrigins[origin];
      syncDomWatcher();
      syncMounts();
    }
    if (changes.mcphee_spelling_targets) {
      targets = (changes.mcphee_spelling_targets.newValue || {})[origin] || [];
      syncDomWatcher();
      syncMounts();
    }
    if (changes.mcphee_spelling_ui) {
      ui = normalizeUi((changes.mcphee_spelling_ui.newValue || {})[origin]);
      applyAllChrome();
    }
    if (changes.mcphee_remote_url) {
      remoteUrl = typeof changes.mcphee_remote_url.newValue === "string"
        ? changes.mcphee_remote_url.newValue.trim() : "";
      if (checker) {
        checker.remote = remoteUrl ? {
          url: remoteUrl,
          credentials: "include",
          queueStorageKey: "mcphee_sync_queue",
          seededStorageKey: "mcphee_sync_seeded",
          onSync: function () {
            mounts.forEach(function (m) { if (m.refresh) m.refresh(); });
          },
        } : null;
        if (checker.remote) checker.syncRemote();
      }
    }
    if (changes.mcphee_telemetry_url) {
      telemetryUrl = typeof changes.mcphee_telemetry_url.newValue === "string"
        ? changes.mcphee_telemetry_url.newValue.trim() : "";
    }
    if (changes.mcphee_llm_config) {
      llmConfig = normalizeLlmConfig(changes.mcphee_llm_config.newValue);
      if (checker && typeof checker.setContextualSynonymsHandler === "function") {
        checker.setContextualSynonymsHandler(makeContextualSynonymsHandler());
      }
    }
    var dictChanged = false;
    function consumeExternal(key, reloadFn) {
      if (!changes[key] || !checker) return;
      if ((pendingSelfWrites[key] || 0) > 0) {
        pendingSelfWrites[key]--;
        return;
      }
      extStoreCache[key] = changes[key].newValue;
      reloadFn.call(checker);
      dictChanged = true;
    }
    consumeExternal("mcphee_dict", checker && checker.loadCustomDict);
    consumeExternal("mcphee_ignored", checker && checker.loadIgnoredWords);
    consumeExternal("mcphee_notrare", checker && checker.loadNotRareWords);
    consumeExternal("mcphee_personal_typos", checker && checker.loadPersonalTypos);
    consumeExternal("mcphee_repeat_exempt", checker && checker.loadRepeatExemptWords);
    consumeExternal("mcphee_snippets", checker && checker.loadSnippets);
    if (dictChanged) {
      mounts.forEach(function (m) { if (m.refresh) m.refresh(); });
    }
  });

  document.addEventListener("click", onClick, true);
  document.addEventListener("keydown", onKeydown, true);
  document.addEventListener("submit", onSubmit, true);

  loadState().then(function () {
    syncDomWatcher();
  });
})();
