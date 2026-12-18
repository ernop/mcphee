// Inject the content script into the tab the user just opened the popup on.
// Firefox MV3 does not run <all_urls> content scripts until host access is
// granted; clicking the toolbar grants activeTab, which is enough for that tab.
var api = typeof browser !== "undefined" ? browser : chrome;

var FILES_JS = ["vendor/typo/typo.min.js", "mcphee.js", "editable.js", "content.js"];
var FILES_CSS = ["mcphee.css", "page.css"];

function ping(tabId) {
  return api.tabs.sendMessage(tabId, { type: "mcphee-spelling-ping" }).then(function (r) {
    return !!(r && r.ok);
  }).catch(function () { return false; });
}

function inject(tabId) {
  return api.scripting.insertCSS({
    target: { tabId: tabId },
    files: FILES_CSS,
  }).catch(function () { /* already present */ }).then(function () {
    return api.scripting.executeScript({
      target: { tabId: tabId },
      files: FILES_JS,
    });
  });
}

function ensure(tabId) {
  return ping(tabId).then(function (ok) {
    if (ok) return { ok: true };
    return inject(tabId).then(function () {
      return new Promise(function (resolve) { setTimeout(resolve, 80); });
    }).then(function () { return ping(tabId); }).then(function (ok2) {
      if (!ok2) return { ok: false, error: "content script did not start" };
      return { ok: true };
    });
  });
}

var LOCAL_TELEMETRY_RE = /^http:\/\/(?:127\.0\.0\.1|localhost)(?::\d+)?\//;

function isPrivateLanHost(rawHost) {
  var host = String(rawHost || "").trim().toLowerCase().replace(/^\[|\]$/g, "");
  if (host === "localhost" || host === "127.0.0.1" || host === "::1") return true;
  if (host.endsWith(".local") || host.endsWith(".localhost") || host.endsWith(".lan")) return true;
  var parts = host.split(".");
  if (parts.length === 4) {
    var nums = parts.map(function (p) { return /^\d+$/.test(p) ? parseInt(p, 10) : -1; });
    if (nums.every(function (n) { return n >= 0 && n <= 255; })) {
      if (nums[0] === 10 || nums[0] === 127) return true;
      if (nums[0] === 192 && nums[1] === 168) return true;
      if (nums[0] === 172 && nums[1] >= 16 && nums[1] <= 31) return true;
      if (nums[0] === 100 && nums[1] >= 64 && nums[1] <= 127) return true;
    }
  }
  return false;
}

function requestContextualSynonyms(cfg, req) {
  cfg = cfg || {};
  var rawUrl = String(cfg.endpointUrl || "").trim();
  var model = String(cfg.model || "").trim();
  var wireFormat = String(cfg.wireFormat || "ollama_chat").trim();
  var apiKey = String(cfg.apiKey || "").trim();
  if (!rawUrl || !model) {
    return Promise.resolve({ ok: false, error: "Configure an AI endpoint URL and model in the extension popup first." });
  }
  var parsedUrl;
  try { parsedUrl = new URL(rawUrl); } catch (e) {
    return Promise.resolve({ ok: false, error: "Invalid AI endpoint URL." });
  }
  if (parsedUrl.protocol !== "https:" && !(parsedUrl.protocol === "http:" && isPrivateLanHost(parsedUrl.hostname))) {
    return Promise.resolve({ ok: false, error: "Plain http:// is only allowed for localhost or LAN hosts." });
  }

  var prompt = [
    "Return ONLY valid JSON with keys \"germanic\", \"romance\", \"greek\", and \"other\".",
    "Each key maps to an array of up to 8 single-word English synonyms that fit the exact sense, tense, number, and part of speech of the target word in the given sentence.",
    "Do not include the target word itself. Do not add markdown or explanations.",
    "Target word: " + String(req.word || ""),
    req.slotLabel ? ("Grammatical form: " + String(req.slotLabel)) : "",
    "Sentence: " + String(req.sentence || ""),
  ].filter(Boolean).join("\n");

  var payload;
  if (wireFormat === "ollama_generate") {
    payload = { model: model, stream: false, prompt: prompt };
  } else if (wireFormat === "ollama_chat") {
    payload = { model: model, stream: false, messages: [{ role: "user", content: prompt }] };
  } else {
    payload = { model: model, temperature: 0.2, messages: [{ role: "user", content: prompt }] };
  }

  var headers = { "Content-Type": "application/json" };
  if (apiKey) headers.Authorization = "Bearer " + apiKey;

  return fetch(rawUrl, {
    method: "POST",
    headers: headers,
    body: JSON.stringify(payload),
  }).then(function (res) {
    return res.text().then(function (text) {
      var body = null;
      try { body = text ? JSON.parse(text) : null; } catch (e) { /* non-JSON proxy body */ }
      if (!res.ok) {
        var detail = (body && body.error && (body.error.message || body.error)) || ("HTTP " + res.status);
        return { ok: false, error: "AI request failed: " + String(detail).slice(0, 160) };
      }
      if (!body || typeof body !== "object") {
        return { ok: false, error: "AI endpoint returned non-JSON response (HTTP " + res.status + ")." };
      }
      var content = "";
      if (wireFormat === "ollama_generate") {
        content = typeof body.response === "string" ? body.response : "";
      } else if (wireFormat === "ollama_chat") {
        content = body.message && typeof body.message.content === "string" ? body.message.content : "";
      } else {
        var c0 = body.choices && body.choices[0];
        content = c0 && c0.message && typeof c0.message.content === "string" ? c0.message.content : "";
      }
      if (!content.trim()) {
        return { ok: false, error: "AI model returned an empty response." };
      }
      return { ok: true, content: content, model: body.model || model };
    });
  }).catch(function (err) {
    return { ok: false, error: "AI endpoint unreachable: " + (err && err.message ? err.message : String(err)) };
  });
}

function sendLocalTelemetry(url, event) {
  if (typeof url !== "string" || !LOCAL_TELEMETRY_RE.test(url)) {
    return Promise.resolve({ ok: false, error: "non-localhost telemetry url rejected" });
  }
  return fetch(url, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(event),
  }).then(function (res) {
    return res.text().then(function (text) {
      var parsed = null;
      try { parsed = text ? JSON.parse(text) : null; } catch (e) { /* non-JSON proxy/server error */ }
      if (!res.ok) {
        console.warn("[mcphee] local telemetry rejected:", res.status, parsed && parsed.error_code);
        return { ok: false, status: res.status };
      }
      return parsed || { ok: true };
    });
  }).catch(function (err) {
    console.warn("[mcphee] local telemetry unreachable:", err && err.message ? err.message : String(err));
    return { ok: false, error: "unreachable" };
  });
}

api.runtime.onMessage.addListener(function (message, sender, sendResponse) {
  if (message && message.type === "mcphee-spelling-ensure") {
    ensure(message.tabId).then(sendResponse).catch(function (err) {
      sendResponse({ ok: false, error: String(err && err.message ? err.message : err) });
    });
    return true;
  }
  if (message && message.type === "mcphee-telemetry-event") {
    sendLocalTelemetry(message.url, message.event).then(sendResponse);
    return true;
  }
  if (message && message.type === "mcphee-contextual-synonyms") {
    requestContextualSynonyms(message.config, message.request).then(sendResponse);
    return true;
  }
});
