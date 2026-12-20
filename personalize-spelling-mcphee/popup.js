var api = typeof browser !== "undefined" ? browser : chrome;

var activeTabId = null;
var activeOrigin = "";
var activeHost = "";
var isRestrictedPage = false;

function restrictedUrl(url) {
  return /^(about:|chrome:|moz-extension:|resource:)/.test(url || "");
}

function parseTabOrigin(url) {
  try {
    var u = new URL(url);
    if (!u.origin || u.origin === "null") return { origin: "", host: "" };
    return { origin: u.origin, host: u.host || u.origin };
  } catch (e) {
    return { origin: "", host: "" };
  }
}

function updateSiteRowDim() {
  var row = document.getElementById("site-enabled-row");
  var globalOn = document.getElementById("enabled").checked;
  row.classList.toggle("dim", !globalOn);
}

function renderTargets(state) {
  var box = document.getElementById("targets");
  box.textContent = "";
  var globalOn = state.enabled !== false;
  var siteOn = state.siteEnabled !== false;
  var isOn = globalOn && siteOn;

  document.getElementById("enabled").checked = globalOn;
  if (activeOrigin) {
    document.getElementById("site-enabled").checked = siteOn;
  }
  updateSiteRowDim();

  if (state.targets.length) {
    var statusNote = !globalOn
      ? " (disabled globally)"
      : (!siteOn ? " (paused on this site)" : "");
    document.getElementById("origin").textContent =
      state.targets.length + " allowed form" + (state.targets.length === 1 ? "" : "s")
      + " on " + state.origin + statusNote;
  } else {
    document.getElementById("origin").textContent = "No forms on this page are allowed yet.";
  }

  state.targets.forEach(function (target, index) {
    var row = document.createElement("div");
    row.className = "row";

    var info = document.createElement("div");
    info.className = "row-info";

    var sel = document.createElement("div");
    sel.className = "sel";
    sel.title = target.guardButton
      ? target.field + "  ->  guarded: " + target.guardButton
      : target.field;
    sel.textContent = target.field;

    var meta = document.createElement("div");
    meta.className = "row-meta";

    var badge = document.createElement("span");
    if (target.mounted) {
      badge.className = "badge badge-active";
      badge.textContent = "active";
    } else if (target.duplicate) {
      badge.className = "badge badge-miss";
      badge.textContent = "duplicate";
    } else if (target.matched && !isOn) {
      badge.className = "badge badge-paused";
      badge.textContent = "paused";
    } else if (target.matched) {
      badge.className = "badge badge-active";
      badge.textContent = "matched";
    } else {
      badge.className = "badge badge-miss";
      badge.textContent = "not on page";
    }
    meta.appendChild(badge);

    if (target.note && target.note !== target.field) {
      var noteEl = document.createElement("span");
      noteEl.className = "row-note";
      noteEl.textContent = target.note;
      noteEl.title = target.note;
      meta.appendChild(noteEl);
    }

    info.append(sel, meta);

    var guardBtn = document.createElement("button");
    if (target.guardButton) {
      guardBtn.textContent = "remove guard";
      guardBtn.className = "guard-on";
      guardBtn.title = "Guarded button: " + target.guardButton;
      guardBtn.addEventListener("click", function () {
        ensureTab().then(function () {
          return api.tabs.sendMessage(activeTabId, { type: "mcphee-spelling-remove-guard", index: index });
        }).then(function (result) {
          renderTargets(result);
        });
      });
    } else {
      guardBtn.textContent = "block submit";
      guardBtn.title = "Teach which submit button to block while this form has misspellings";
      guardBtn.addEventListener("click", function () {
        ensureTab().then(function () {
          return api.tabs.sendMessage(activeTabId, { type: "mcphee-spelling-teach-guard", index: index });
        }).then(function () { window.close(); });
      });
    }

    var del = document.createElement("button");
    del.textContent = "remove";
    del.addEventListener("click", function () {
      ensureTab().then(function () {
        return api.tabs.sendMessage(activeTabId, { type: "mcphee-spelling-remove", index: index });
      }).then(function (result) {
        renderTargets(result);
      });
    });

    row.append(info, guardBtn, del);
    box.appendChild(row);
  });
}

function ensureTab() {
  return api.runtime.sendMessage({ type: "mcphee-spelling-ensure", tabId: activeTabId }).then(function (r) {
    if (!r || !r.ok) throw new Error(r && r.error ? r.error : "no content script");
    return r;
  });
}

function loadState() {
  return ensureTab().then(function () {
    return api.tabs.sendMessage(activeTabId, { type: "mcphee-spelling-state" });
  }).then(renderTargets);
}

function reloadTabState() {
  if (isRestrictedPage || activeTabId === null) return Promise.resolve();
  return ensureTab().then(function () {
    return api.tabs.sendMessage(activeTabId, { type: "mcphee-spelling-reload-state" });
  }).then(renderTargets).catch(function () {});
}

function checkHostPermission() {
  var grantBtn = document.getElementById("grant-host");
  if (!api.permissions || !api.permissions.contains) return;
  api.permissions.contains({ origins: ["<all_urls>"] }).then(function (have) {
    grantBtn.classList.toggle("hidden", !!have);
  }).catch(function () {});
}

document.getElementById("grant-host").addEventListener("click", function () {
  if (!api.permissions || !api.permissions.request) return;
  api.permissions.request({ origins: ["<all_urls>"] }).then(function (granted) {
    if (granted) {
      document.getElementById("grant-host").classList.add("hidden");
      if (!isRestrictedPage && activeTabId !== null) {
        loadState().catch(function () {});
      }
    }
  }).catch(function () {});
});

api.tabs.query({ active: true, currentWindow: true }).then(function (tabs) {
  if (!tabs.length) return;
  activeTabId = tabs[0].id;
  var url = tabs[0].url || "";
  if (restrictedUrl(url)) {
    isRestrictedPage = true;
    document.getElementById("origin").textContent =
      "Open the page you write on (not this browser page), then click Allow personalized-spelling on a form on this page.";
    document.getElementById("teach").disabled = true;
    return;
  }
  var parsed = parseTabOrigin(url);
  activeOrigin = parsed.origin;
  activeHost = parsed.host;
  if (activeOrigin) {
    document.getElementById("site-enabled-text").textContent = "Enabled on " + activeHost;
    document.getElementById("site-enabled-row").classList.remove("hidden");
    api.storage.local.get("mcphee_spelling_disabled_origins").then(function (data) {
      var disabled = data.mcphee_spelling_disabled_origins || {};
      document.getElementById("site-enabled").checked = !disabled[activeOrigin];
      updateSiteRowDim();
    });
  }
  checkHostPermission();
  loadState().catch(function () {
    document.getElementById("origin").textContent =
      "Click Allow personalized-spelling on a form on this page, then click the box you write in.";
  });
});

document.getElementById("teach").addEventListener("click", function () {
  ensureTab()
    .then(function () {
      return api.tabs.sendMessage(activeTabId, { type: "mcphee-spelling-teach" });
    })
    .then(function () { window.close(); })
    .catch(function () {
      document.getElementById("origin").textContent =
        "Reload this page, then click Allow personalized-spelling on a form on this page.";
    });
});

api.storage.local.get([
  "mcphee_spelling_enabled",
  "mcphee_dict",
  "mcphee_remote_url",
  "mcphee_telemetry_url",
  "mcphee_llm_config",
]).then(function (data) {
  document.getElementById("enabled").checked = data.mcphee_spelling_enabled !== false;
  updateSiteRowDim();
  document.getElementById("dict").textContent =
    "Personal dictionary: " + (data.mcphee_dict || []).length + " words (shared across sites in this browser).";
  document.getElementById("remote-url").value = data.mcphee_remote_url || "";
  document.getElementById("telemetry-url").value = data.mcphee_telemetry_url || "";
  var llm = data.mcphee_llm_config || {};
  document.getElementById("llm-url").value = llm.endpointUrl || "";
  document.getElementById("llm-model").value = llm.model || "";
  document.getElementById("llm-format").value = llm.wireFormat || "ollama_chat";
  document.getElementById("llm-key").value = llm.apiKey || "";
});

document.getElementById("enabled").addEventListener("change", function (event) {
  updateSiteRowDim();
  api.storage.local.set({ mcphee_spelling_enabled: event.target.checked }).then(reloadTabState);
});

document.getElementById("site-enabled").addEventListener("change", function (event) {
  if (!activeOrigin) return;
  var enableSite = event.target.checked;
  api.storage.local.get("mcphee_spelling_disabled_origins").then(function (data) {
    var disabled = Object.assign({}, data.mcphee_spelling_disabled_origins || {});
    if (enableSite) delete disabled[activeOrigin];
    else disabled[activeOrigin] = true;
    return api.storage.local.set({ mcphee_spelling_disabled_origins: disabled });
  }).then(reloadTabState);
});

document.getElementById("sync-toggle").addEventListener("click", function () {
  document.getElementById("sync-box").classList.toggle("open");
});

document.getElementById("ai-toggle").addEventListener("click", function () {
  document.getElementById("ai-box").classList.toggle("open");
});

document.getElementById("remote-save").addEventListener("click", function () {
  var value = document.getElementById("remote-url").value.trim();
  api.storage.local.set({ mcphee_remote_url: value });
});

document.getElementById("telemetry-save").addEventListener("click", function () {
  var value = document.getElementById("telemetry-url").value.trim();
  api.storage.local.set({ mcphee_telemetry_url: value });
});

document.getElementById("llm-save").addEventListener("click", function () {
  var endpointUrl = document.getElementById("llm-url").value.trim();
  var model = document.getElementById("llm-model").value.trim();
  var wireFormat = document.getElementById("llm-format").value;
  var apiKey = document.getElementById("llm-key").value.trim();
  api.storage.local.set({
    mcphee_llm_config: endpointUrl && model
      ? { endpointUrl: endpointUrl, model: model, wireFormat: wireFormat, apiKey: apiKey }
      : null,
  });
});
