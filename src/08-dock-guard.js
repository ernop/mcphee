  // ---------- dock: batteries-included layout ----------

  Checker.prototype.dock = function (textarea, opts) {
    opts = opts || {};
    var storageKey = opts.modeStorageKey || "mcphee_panel_mode";
    var fraction = opts.panelFraction || 0.3;
    var mode;
    try {
      mode = opts.mode || localStorage.getItem(storageKey) || "inline";
    } catch (e) { mode = opts.mode || "inline"; }
    if (mode !== "inline" && mode !== "drawer") mode = "inline";

    var wrap = document.createElement("div");
    wrap.className = "mcphee-dock";
    textarea.parentNode.insertBefore(wrap, textarea);
    var main = document.createElement("div");
    main.className = "mcphee-dock-main";
    var side = document.createElement("div");
    side.className = "mcphee-dock-side";
    side.style.flex = "0 0 " + Math.round(fraction * 100) + "%";
    wrap.appendChild(main);
    wrap.appendChild(side);
    main.appendChild(textarea);

    var drawer = document.createElement("div");
    drawer.className = "mcphee-drawer";
    document.body.appendChild(drawer);
    var handle = null;
    if (opts.handle !== false) {
      handle = document.createElement("button");
      handle.type = "button";
      handle.className = "mcphee-drawer-handle";
      handle.textContent = "\u2713 spelling";
      handle.addEventListener("click", function () { api.toggleDrawer(); });
      document.body.appendChild(handle);
    }

    var chrome = document.createElement("div");
    chrome.className = "mcphee-dock-bar";
    var modeBtn = document.createElement("button");
    modeBtn.type = "button";
    modeBtn.className = "mcphee-panel-btn mcphee-dock-modebtn";
    modeBtn.addEventListener("click", function () {
      api.setMode(mode === "inline" ? "drawer" : "inline");
    });
    var closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "mcphee-panel-btn mcphee-dock-closebtn";
    closeBtn.textContent = "\u00d7";
    closeBtn.title = "Close";
    closeBtn.addEventListener("click", function () { api.closeDrawer(); });
    chrome.appendChild(modeBtn);
    chrome.appendChild(closeBtn);

    var panelContainer = document.createElement("div");

    function applyMode() {
      modeBtn.textContent = mode === "inline" ? "\u21e5 side drawer" : "\u21e4 dock inline";
      modeBtn.title = mode === "inline"
        ? "Move the panel into a slide-out drawer at the screen edge"
        : "Dock the panel beside the text";
      closeBtn.style.display = mode === "drawer" ? "" : "none";
      if (handle) handle.style.display = mode === "drawer" ? "" : "none";
      if (mode === "inline") {
        side.appendChild(chrome);
        side.appendChild(panelContainer);
        side.style.display = "";
        drawer.classList.remove("mcphee-drawer-open");
      } else {
        drawer.appendChild(chrome);
        drawer.appendChild(panelContainer);
        side.style.display = "none";
      }
    }

    var api = {
      getMode: function () { return mode; },
      setMode: function (m) {
        if (m !== "inline" && m !== "drawer") return;
        mode = m;
        try { localStorage.setItem(storageKey, m); } catch (e) { /* private mode */ }
        applyMode();
        if (mode === "drawer") api.openDrawer();
        else if (api.panel) api.panel.refresh();
      },
      openDrawer: function () {
        if (mode === "drawer") {
          drawer.classList.add("mcphee-drawer-open");
          if (api.panel) api.panel.refresh();
        }
      },
      closeDrawer: function () { drawer.classList.remove("mcphee-drawer-open"); },
      toggleDrawer: function () {
        if (drawer.classList.contains("mcphee-drawer-open")) api.closeDrawer();
        else api.openDrawer();
      },
      detach: function () {
        api.panel.detach();
        api.controller.detach();
        wrap.parentNode.insertBefore(textarea, wrap);
        wrap.remove();
        drawer.remove();
        if (handle) handle.remove();
      },
    };

    applyMode();
    api.controller = this.attach(textarea, Object.assign({}, opts, { deferInitialRefresh: true }));
    api.panel = this.attachPanel({
      textarea: textarea,
      container: panelContainer,
      controller: api.controller,
      profile: opts.profile,
      rules: opts.rules,
      checkers: opts.checkers,
      onChange: opts.onChange,
      followViewport: opts.followViewport,
      followCaret: opts.followCaret,
      formalityStorageKey: opts.formalityStorageKey,
      ruleOverridesStorageKey: opts.ruleOverridesStorageKey,
    });
    return api;
  };

  // ---------- form submit gating ----------

  function issueMatches(issue, blockOn) {
    return blockOn.indexOf(issue.kind) !== -1
      || (issue.classification && blockOn.indexOf(issue.classification) !== -1);
  }

  Checker.prototype.guardForm = function (form, options) {
    var self = this;
    options = options || {};
    var fields = options.fields || Array.prototype.slice.call(form.querySelectorAll("textarea"));
    var blockOn = options.blockOn || ["misspelled"];
    var analyzeOpts = {
      profile: options.profile,
      rules: options.rules,
      checkers: options.checkers,
    };

    function blockedFields() {
      var blocked = [];
      var guardOpts = Object.assign({}, analyzeOpts, { includeFixes: false });
      fields.forEach(function (field) {
        var issues = self.analyze(field.value, guardOpts).filter(function (issue) {
          return issueMatches(issue, blockOn);
        });
        if (issues.length) blocked.push({ field: field, issues: issues });
      });
      return blocked;
    }

    function onSubmit(event) {
      var blocked = blockedFields();
      if (!blocked.length) return;
      event.preventDefault();
      if (options.onBlock) {
        options.onBlock(blocked);
      } else {
        blocked[0].field.focus();
      }
    }

    form.addEventListener("submit", onSubmit, true);

    var watchTimer = null;
    var submitButtons = [];
    var updateButtons = null;
    if (options.watch) {
      submitButtons = Array.prototype.slice.call(
        form.querySelectorAll('button[type="submit"], button:not([type]), input[type="submit"]'));
      updateButtons = function () {
        var count = 0;
        blockedFields().forEach(function (b) { count += b.issues.length; });
        submitButtons.forEach(function (btn) {
          btn.disabled = count > 0;
          btn.title = count > 0
            ? count + " spelling issue" + (count === 1 ? "" : "s") + " \u2014 fix or add to dictionary"
            : "";
        });
      };
      fields.forEach(function (f) { f.addEventListener("input", updateButtons); });
      watchTimer = setInterval(updateButtons, 1000);
      updateButtons();
    }

    return {
      check: blockedFields,
      detach: function () {
        form.removeEventListener("submit", onSubmit, true);
        if (updateButtons) {
          fields.forEach(function (f) { f.removeEventListener("input", updateButtons); });
        }
        if (watchTimer) clearInterval(watchTimer);
        submitButtons.forEach(function (btn) { btn.disabled = false; btn.title = ""; });
      },
    };
  };
