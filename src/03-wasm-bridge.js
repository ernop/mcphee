  // ---------- Rust WASM bridge, storage/sync shell, and Checker facade ----------

  var _defaultWasmUrl = (function () {
    try {
      if (typeof document !== "undefined" && document.currentScript && document.currentScript.src) {
        var src = document.currentScript.src;
        if (/mcphee\.js(?:[?#].*)?$/.test(src)) {
          return src.replace(/mcphee\.js(?:[?#].*)?$/, "mcphee_core.wasm");
        }
      }
    } catch (e) { /* non-DOM realm */ }
    return "mcphee_core.wasm";
  })();

  var _utf8Encoder = new TextEncoder();
  var _utf8Decoder = new TextDecoder("utf-8");
  var _wasmInstanceByUrl = new Map();
  var _wasmPromiseByUrl = new Map();
  var _defaultWasmInstance = null;

  function _resolveWasmBytes(wasmUrl, wasmBytes) {
    if (wasmBytes) {
      return Promise.resolve(wasmBytes instanceof Uint8Array ? wasmBytes : new Uint8Array(wasmBytes));
    }
    var url = wasmUrl || _defaultWasmUrl;
    return fetch(url).then(function (r) {
      if (!r.ok) throw new Error("McPhee: failed to load WASM " + url + " (HTTP " + r.status + ")");
      return r.arrayBuffer();
    }).then(function (buf) {
      return new Uint8Array(buf);
    });
  }

  function initWasm(options) {
    options = options || {};
    if (options.wasmUrl && options.wasmBytes) {
      return Promise.reject(new Error("McPhee.initWasm: pass either wasmUrl or wasmBytes, not both"));
    }
    if (options.wasmBytes) {
      return _resolveWasmBytes(null, options.wasmBytes).then(function (bytes) {
        return WebAssembly.instantiate(bytes, {});
      }).then(function (res) {
        var inst = res.instance || res;
        if (!_defaultWasmInstance) _defaultWasmInstance = inst;
        return inst;
      });
    }
    var url = options.wasmUrl || _defaultWasmUrl;
    if (_wasmInstanceByUrl.has(url)) {
      return Promise.resolve(_wasmInstanceByUrl.get(url));
    }
    if (_wasmPromiseByUrl.has(url)) {
      return _wasmPromiseByUrl.get(url);
    }
    var p = _resolveWasmBytes(url, null).then(function (bytes) {
      return WebAssembly.instantiate(bytes, {});
    }).then(function (res) {
      var inst = res.instance || res;
      _wasmInstanceByUrl.set(url, inst);
      if (!_defaultWasmInstance) _defaultWasmInstance = inst;
      return inst;
    }).catch(function (err) {
      _wasmPromiseByUrl.delete(url);
      throw err;
    });
    _wasmPromiseByUrl.set(url, p);
    return p;
  }

  function _requireDefaultWasm() {
    if (!_defaultWasmInstance) {
      throw new Error("McPhee: WASM engine is not initialized; await McPhee.create() or McPhee.initWasm() first");
    }
    return _defaultWasmInstance.exports;
  }

  function _allocCopy(exports, bytes) {
    var len = bytes.length;
    var ptr = exports.mcphee_alloc(len) >>> 0;
    if (len > 0) {
      if (ptr === 0) {
        throw new Error("McPhee: WASM allocation failed for " + len + " bytes");
      }
      new Uint8Array(exports.memory.buffer, ptr, len).set(bytes);
    }
    return { ptr: ptr, len: len };
  }

  function _readOutString(exports, outPtr) {
    var ptr = outPtr >>> 0;
    var outLen = exports.mcphee_result_len() >>> 0;
    var view = new Uint8Array(exports.memory.buffer, ptr, outLen);
    return _utf8Decoder.decode(view);
  }

  function _wasmDispatchOn(exports, handle, cmd, args) {
    var reqBytes = _utf8Encoder.encode(JSON.stringify({ cmd: cmd, args: args || {} }));
    var req = _allocCopy(exports, reqBytes);
    var outPtr;
    try {
      outPtr = exports.mcphee_dispatch(handle, req.ptr, req.len);
    } finally {
      exports.mcphee_dealloc(req.ptr, req.len);
    }
    var raw = _readOutString(exports, outPtr);
    var parsed = JSON.parse(raw);
    if (!parsed.ok) {
      throw new Error(parsed.error || ("McPhee WASM command failed: " + cmd));
    }
    return parsed.result;
  }

  function _wasmLoadDictOn(exports, handle, is2026, affBytes, dicBytes) {
    var aff = _allocCopy(exports, affBytes);
    var dic = null;
    var outPtr;
    try {
      dic = _allocCopy(exports, dicBytes);
      outPtr = exports.mcphee_load_dict(handle, is2026 ? 1 : 0, aff.ptr, aff.len, dic.ptr, dic.len);
    } finally {
      if (dic) exports.mcphee_dealloc(dic.ptr, dic.len);
      exports.mcphee_dealloc(aff.ptr, aff.len);
    }
    var raw = _readOutString(exports, outPtr);
    var parsed = JSON.parse(raw);
    if (!parsed.ok) {
      throw new Error(parsed.error || "McPhee WASM dictionary load failed");
    }
    return parsed.result;
  }

  function _wasmLoadAssetOn(exports, handle, kind, dataBytes) {
    var kindBytes = _utf8Encoder.encode(kind);
    var kAlloc = _allocCopy(exports, kindBytes);
    var dAlloc = null;
    var outPtr;
    try {
      dAlloc = _allocCopy(exports, dataBytes);
      outPtr = exports.mcphee_load_asset(handle, kAlloc.ptr, kAlloc.len, dAlloc.ptr, dAlloc.len);
    } finally {
      if (dAlloc) exports.mcphee_dealloc(dAlloc.ptr, dAlloc.len);
      exports.mcphee_dealloc(kAlloc.ptr, kAlloc.len);
    }
    var raw = _readOutString(exports, outPtr);
    var parsed = JSON.parse(raw);
    if (!parsed.ok) {
      throw new Error(parsed.error || ("McPhee WASM asset load failed: " + kind));
    }
    return parsed.result;
  }

  function capsStyle(id) {
    for (var i = 0; i < CAPS_STYLES.length; i++) {
      if (CAPS_STYLES[i].id === id) return CAPS_STYLES[i];
    }
    throw new Error("McPhee: unknown caps style '" + id + "'");
  }

  function rulesFromCheckers(checkers) {
    var rules = { misspelled: false };
    (checkers || []).forEach(function (c) {
      if (c.rule === "misspelled") {
        rules.misspelled = rules.misspelled || !!c.enabled;
      } else {
        rules[c.rule] = !!c.enabled;
      }
    });
    return rules;
  }

  // ---------- storage helpers ----------

  function readStorageJson(key, fallback) {
    try {
      var raw = localStorage.getItem(key);
      return raw ? JSON.parse(raw) : fallback;
    } catch (e) {
      return fallback;
    }
  }

  function writeStorageJson(key, value) {
    try {
      localStorage.setItem(key, JSON.stringify(value));
      return true;
    } catch (e) {
      return false;
    }
  }

  function subtractSyncedQueue(current, sent) {
    var keys = ["add", "remove", "ignoreAdd", "ignoreRemove", "notRareAdd", "notRareRemove"];
    var next = {};
    var remaining = 0;
    keys.forEach(function (k) {
      var sentSet = new Set(sent[k] || []);
      next[k] = (current[k] || []).filter(function (item) { return !sentSet.has(item); });
      remaining += next[k].length;
    });
    return { queue: next, remaining: remaining };
  }

  // ---------- PersonalStyle facade (backed by Rust mcphee-core) ----------

  var PersonalStyle = {
    validate: function (bundle) {
      return _wasmDispatchOn(_requireDefaultWasm(), 0, "validatePersonalStyle", { bundle: bundle });
    },
    findQuotedSpans: function (text) {
      return _wasmDispatchOn(_requireDefaultWasm(), 0, "findQuotedSpans", { text: String(text || "") });
    },
    preserveCase: function (observed, replacement) {
      return _wasmDispatchOn(_requireDefaultWasm(), 0, "preserveStyleCase", {
        observed: String(observed || ""),
        replacement: String(replacement || ""),
      });
    },
  };

  // ---------- Checker facade (state + storage + sync in JS; analysis in Rust WASM) ----------

  function Checker(wasmInstance, handle, options, stats) {
    options = options || {};
    stats = stats || {};
    this._wasmInstance = wasmInstance;
    this._handle = handle;
    this.storage = options.storage && typeof options.storage.load === "function"
      && typeof options.storage.save === "function"
      ? options.storage
      : { load: readStorageJson, save: writeStorageJson };
    this.storageKey = options.customDictStorageKey || "mcphee_custom_dict";
    this.extraWords = new Set((options.extraWords || []).map(spellingKey));
    this._lastExtraSig = "";
    this.cultureWords = new Set((options.cultureWords || []).map(spellingKey));
    this.exclude = options.exclude !== undefined ? options.exclude : undefined;

    this.defaultProfile = options.profile && PROFILES[options.profile] ? options.profile : "standard";
    this.defaultRuleOverrides = options.rules || {};
    this.defaultCheckerOverrides = options.checkers || {};
    this.echoWindowWords = options.echoWindowWords || 50;
    this.echoCommonRank = options.echoCommonRank || 2000;
    this.obscureRank = options.obscureRank || 10000;
    this._autofixOverrides = options.autofixMap || null;

    this.personalTyposStorageKey = options.personalTyposStorageKey || (this.storageKey + ":personal_typos");
    this.personalTypos = {};
    this.loadPersonalTypos();
    if (options.personalTypos && typeof options.personalTypos === "object") {
      Object.keys(options.personalTypos).forEach(function (k) {
        var lk = spellingKey(k);
        var val = String(options.personalTypos[k] || "").trim();
        if (lk && val) this.personalTypos[lk] = val;
      }, this);
    }

    this.snippetsStorageKey = options.snippetsStorageKey || (this.storageKey + ":snippets");
    this.snippets = [];
    this.loadSnippets();

    this.personalStyleStorageKey = options.personalStyleStorageKey || (this.storageKey + ":personal_style");
    this.personalStyle = {
      schemaVersion: 1,
      customWords: [],
      personalTypos: [],
      shorthands: [],
      preferredForms: [],
      consistencyRules: [],
    };
    this.loadPersonalStyle();

    this.customWords = new Set();
    this.loadCustomDict();

    this.ignoreStorageKey = options.ignoreStorageKey || (this.storageKey + ":ignored");
    this.ignoredWords = new Set();
    this.loadIgnoredWords();

    this.repeatExemptStorageKey = options.repeatExemptStorageKey || (this.storageKey + ":repeat_exempt");
    this.repeatExemptWords = new Set();
    this.loadRepeatExemptWords();

    this.notRareStorageKey = options.notRareStorageKey || (this.storageKey + ":notrare");
    this.notRareWords = new Set();
    this.loadNotRareWords();

    this.ignoredRepeats = new Set();
    this.ignoredOriginSuggestions = new Set();

    // Compatibility stats properties inspected by UI, hosts, and tests.
    this.stats = stats;
    this.bigrams = stats.bigramCount > 0 ? { size: stats.bigramCount } : null;
    this.origins = stats.originCount > 0 ? { wordToOrigin: { size: stats.originCount } } : null;
    this.thesaurusUrl = options.thesaurusUrl || null;
    this.thesaurus = stats.thesaurusRoots > 0
      ? { roots: { size: stats.thesaurusRoots }, verbs: { size: stats.thesaurusVerbs } }
      : null;
    this._thesaurusPromise = null;
    this.contextualSynonyms = typeof options.contextualSynonyms === "function"
      ? options.contextualSynonyms
      : null;

    this.remote = options.remote && options.remote.url ? options.remote : null;
    this.syncQueueKey = (this.remote && this.remote.queueStorageKey) || (this.storageKey + ":sync_queue");
    this.syncSeededKey = (this.remote && this.remote.seededStorageKey) || (this.storageKey + ":sync_seeded");
    this.modality = options.modality || "web_editor";
    this.onTelemetry = typeof options.onTelemetry === "function" ? options.onTelemetry : null;
    this._syncInFlight = null;

    if (options.personalStyle && typeof options.personalStyle === "object") {
      this.setPersonalStyle(options.personalStyle, { persist: false });
    }
    this._syncAllToRust();
  }

  Checker.prototype._requireAlive = function () {
    if (!this._handle || !this._wasmInstance) {
      throw new Error("McPhee: checker has been destroyed");
    }
    return this._wasmInstance.exports;
  };

  Checker.prototype._dispatch = function (cmd, args) {
    var exports = this._requireAlive();
    return _wasmDispatchOn(exports, this._handle, cmd, args);
  };

  Checker.prototype._syncAllToRust = function () {
    var extraArr = Array.from(this.extraWords).sort();
    this._lastExtraSig = extraArr.join("\u0000");
    var cfg = {
      defaultProfile: this.defaultProfile,
      defaultRuleOverrides: this.defaultRuleOverrides,
      defaultCheckerOverrides: this.defaultCheckerOverrides,
      echoWindowWords: this.echoWindowWords,
      echoCommonRank: this.echoCommonRank,
      obscureRank: this.obscureRank,
      personalTypos: this.personalTypos,
      customWords: Array.from(this.customWords),
      extraWords: extraArr,
      cultureWords: Array.from(this.cultureWords),
      ignoredWords: Array.from(this.ignoredWords),
      notRareWords: Array.from(this.notRareWords),
      repeatExemptWords: Array.from(this.repeatExemptWords),
      ignoredRepeats: Array.from(this.ignoredRepeats),
      ignoredOriginSuggestions: Array.from(this.ignoredOriginSuggestions),
      snippets: this.snippets.map(function (s) {
        return { trigger: s.trigger, expansion: s.expansion, isPrivate: s.isPrivate };
      }),
      personalStyle: this.personalStyle,
    };
    if (this._autofixOverrides) cfg.autofixMap = this._autofixOverrides;
    this._dispatch("configure", cfg);
  };

  Checker.prototype._syncVolatileToRust = function () {
    var extraArr = Array.from(this.extraWords).sort();
    var sig = extraArr.join("\u0000");
    if (sig !== this._lastExtraSig) {
      this._lastExtraSig = sig;
      this._dispatch("configure", { extraWords: extraArr });
    }
  };

  Checker.prototype.destroy = function () {
    if (this._handle && this._wasmInstance) {
      this._wasmInstance.exports.mcphee_destroy(this._handle);
    }
    this._handle = 0;
    this._wasmInstance = null;
    this._thesaurusPromise = null;
    this._syncInFlight = null;
  };

  Checker.prototype.setTelemetryHandler = function (fn) {
    this.onTelemetry = typeof fn === "function" ? fn : null;
  };

  Checker.prototype.setContextualSynonymsHandler = function (fn) {
    this.contextualSynonyms = typeof fn === "function" ? fn : null;
  };

  Checker.prototype._emitTelemetry = function (event) {
    if (!this.onTelemetry || !event) return;
    try {
      this.onTelemetry(Object.assign({
        ts_ms: Date.now(),
        operation_id: event.operation_id || createOperationId(),
        modality: event.modality || this.modality,
      }, event));
    } catch (e) {
      // Telemetry callbacks must never interrupt editing.
    }
  };

  Checker.prototype._readStore = function (key, fallback) {
    return this.storage.load(key, fallback);
  };

  Checker.prototype._writeStore = function (key, value) {
    return this.storage.save(key, value);
  };

  // ---------- remote dictionary hub sync ----------

  Checker.prototype._readSyncQueue = function () {
    var empty = {
      add: [], remove: [],
      ignoreAdd: [], ignoreRemove: [],
      notRareAdd: [], notRareRemove: [],
    };
    var q = this._readStore(this.syncQueueKey, empty);
    if (!q || typeof q !== "object") return empty;
    return {
      add: Array.isArray(q.add) ? q.add : [],
      remove: Array.isArray(q.remove) ? q.remove : [],
      ignoreAdd: Array.isArray(q.ignoreAdd) ? q.ignoreAdd : [],
      ignoreRemove: Array.isArray(q.ignoreRemove) ? q.ignoreRemove : [],
      notRareAdd: Array.isArray(q.notRareAdd) ? q.notRareAdd : [],
      notRareRemove: Array.isArray(q.notRareRemove) ? q.notRareRemove : [],
    };
  };

  Checker.prototype._queueSync = function (addKey, removeKey, word) {
    if (!this.remote || !word) return;
    var q = this._readSyncQueue();
    q[removeKey] = q[removeKey].filter(function (w) { return w !== word; });
    if (q[addKey].indexOf(word) === -1) q[addKey].push(word);
    this._writeStore(this.syncQueueKey, q);
    this.syncRemote();
  };

  Checker.prototype._remoteHeaders = function (isPost) {
    var headers = {};
    if (this.remote && this.remote.headers) {
      var extra = typeof this.remote.headers === "function"
        ? this.remote.headers()
        : this.remote.headers;
      if (extra && typeof extra === "object") Object.assign(headers, extra);
    }
    if (isPost) headers["Content-Type"] = "application/json";
    return headers;
  };

  Checker.prototype._applyRemoteState = function (data, pendingQueue) {
    if (!data || typeof data !== "object") return false;
    var q = pendingQueue || {};
    var changed = false;
    if (Array.isArray(data.words)) {
      var nextWords = new Set(data.words.map(spellingKey).filter(Boolean));
      (q.remove || []).forEach(function (w) { nextWords.delete(spellingKey(w)); });
      (q.add || []).forEach(function (w) { var k = spellingKey(w); if (k) nextWords.add(k); });
      if (nextWords.size !== this.customWords.size
        || Array.from(nextWords).some(function (w) { return !this.customWords.has(w); }, this)) {
        this.customWords = nextWords;
        this.saveCustomDict();
        changed = true;
      }
    }
    if (Array.isArray(data.ignored)) {
      var nextIgnored = new Set(data.ignored.map(spellingKey).filter(Boolean));
      (q.ignoreRemove || []).forEach(function (w) { nextIgnored.delete(spellingKey(w)); });
      (q.ignoreAdd || []).forEach(function (w) { var k = spellingKey(w); if (k) nextIgnored.add(k); });
      if (nextIgnored.size !== this.ignoredWords.size
        || Array.from(nextIgnored).some(function (w) { return !this.ignoredWords.has(w); }, this)) {
        this.ignoredWords = nextIgnored;
        this.saveIgnoredWords();
        changed = true;
      }
    }
    if (Array.isArray(data.notRare)) {
      var nextNotRare = new Set(data.notRare.map(function (w) { return pluralKey(normWord(w)); }).filter(Boolean));
      (q.notRareRemove || []).forEach(function (w) { nextNotRare.delete(pluralKey(normWord(w))); });
      (q.notRareAdd || []).forEach(function (w) { var k = pluralKey(normWord(w)); if (k) nextNotRare.add(k); });
      if (nextNotRare.size !== this.notRareWords.size
        || Array.from(nextNotRare).some(function (w) { return !this.notRareWords.has(w); }, this)) {
        this.notRareWords = nextNotRare;
        this.saveNotRareWords();
        changed = true;
      }
    }
    if (changed) {
      this._syncAllToRust();
    }
    return changed;
  };

  function queueCount(q) {
    if (!q) return 0;
    return (q.add ? q.add.length : 0) + (q.remove ? q.remove.length : 0)
      + (q.ignoreAdd ? q.ignoreAdd.length : 0) + (q.ignoreRemove ? q.ignoreRemove.length : 0)
      + (q.notRareAdd ? q.notRareAdd.length : 0) + (q.notRareRemove ? q.notRareRemove.length : 0);
  }

  Checker.prototype.syncRemote = function () {
    if (!this._handle || !this._wasmInstance) {
      return Promise.reject(new Error("McPhee: checker has been destroyed"));
    }
    if (!this.remote || !this.remote.url || typeof fetch !== "function") {
      return Promise.resolve({ ok: false, skipped: true });
    }
    if (this._syncInFlight) return this._syncInFlight;
    var self = this;
    var reqUrl = this.remote.url;
    var queue = this._readSyncQueue();
    var hasQueue = queueCount(queue) > 0;
    var alreadySeeded = !!this._readStore(this.syncSeededKey, false);
    var localSeed = !hasQueue && !alreadySeeded
      && !!(this.customWords.size || this.ignoredWords.size || this.notRareWords.size);
    var method = hasQueue ? "POST" : "GET";
    var fetchOpts = {
      method: method,
      credentials: this.remote.credentials || "same-origin",
      headers: this._remoteHeaders(method === "POST"),
    };
    if (method === "POST") {
      fetchOpts.body = JSON.stringify({
        add: queue.add,
        remove: queue.remove,
        ignoreAdd: queue.ignoreAdd,
        ignoreRemove: queue.ignoreRemove,
        notRareAdd: queue.notRareAdd,
        notRareRemove: queue.notRareRemove,
      });
    }
    var run = fetch(reqUrl, fetchOpts).then(function (r) {
      if (!r.ok) throw new Error("HTTP " + r.status);
      return r.json();
    }).then(function (data) {
      if (!self._handle || !self._wasmInstance || !self.remote || self.remote.url !== reqUrl) {
        return { ok: false, skipped: true };
      }
      var liveQueue = self._readSyncQueue();
      var pendingAfter = 0;
      if (hasQueue) {
        var sub = subtractSyncedQueue(liveQueue, queue);
        liveQueue = sub.queue;
        self._writeStore(self.syncQueueKey, liveQueue);
        pendingAfter = sub.remaining;
      } else {
        // Re-check queue for mutations queued while GET was in flight.
        pendingAfter = queueCount(liveQueue);
      }
      var changed = false;
      if (localSeed && data && typeof data === "object") {
        var prevWordsSize = self.customWords.size;
        var prevIgnoredSize = self.ignoredWords.size;
        var prevNotRareSize = self.notRareWords.size;
        var serverWords = new Set((data.words || []).map(spellingKey).filter(Boolean));
        var serverIgnored = new Set((data.ignored || []).map(spellingKey).filter(Boolean));
        var serverNotRare = new Set((data.notRare || []).map(function (w) { return pluralKey(normWord(w)); }).filter(Boolean));
        var missingWords = Array.from(self.customWords).filter(function (w) { return !serverWords.has(w); });
        var missingIgnored = Array.from(self.ignoredWords).filter(function (w) { return !serverIgnored.has(w); });
        var missingNotRare = Array.from(self.notRareWords).filter(function (w) { return !serverNotRare.has(w); });
        serverWords.forEach(function (w) { self.customWords.add(w); });
        serverIgnored.forEach(function (w) { self.ignoredWords.add(w); });
        serverNotRare.forEach(function (w) { self.notRareWords.add(w); });
        changed = self.customWords.size !== prevWordsSize
          || self.ignoredWords.size !== prevIgnoredSize
          || self.notRareWords.size !== prevNotRareSize;
        if (changed) {
          self.saveCustomDict();
          self.saveIgnoredWords();
          self.saveNotRareWords();
          self._syncAllToRust();
        }
        self._writeStore(self.syncSeededKey, true);
        if (missingWords.length || missingIgnored.length || missingNotRare.length || pendingAfter > 0) {
          missingWords.forEach(function (w) { if (liveQueue.add.indexOf(w) === -1) liveQueue.add.push(w); });
          missingIgnored.forEach(function (w) { if (liveQueue.ignoreAdd.indexOf(w) === -1) liveQueue.ignoreAdd.push(w); });
          missingNotRare.forEach(function (w) { if (liveQueue.notRareAdd.indexOf(w) === -1) liveQueue.notRareAdd.push(w); });
          self._writeStore(self.syncQueueKey, liveQueue);
          self._syncInFlight = null;
          return self.syncRemote();
        }
      } else {
        self._writeStore(self.syncSeededKey, true);
        // Apply incoming snapshot while preserving any local mutations still queued!
        changed = self._applyRemoteState(data, liveQueue);
        if (pendingAfter > 0) {
          self._syncInFlight = null;
          return self.syncRemote();
        }
      }
      if (self.remote && typeof self.remote.onSync === "function") {
        self.remote.onSync(Object.assign({ changed: changed }, data));
      }
      return Object.assign({ ok: true, changed: changed }, data);
    }).catch(function (err) {
      console.warn("McPhee: dictionary sync failed:", err);
      return { ok: false, error: err };
    }).finally(function () {
      if (self._syncInFlight === run) self._syncInFlight = null;
    });
    this._syncInFlight = run;
    return run;
  };

  // ---------- personal lists & state mutators ----------

  Checker.prototype.ignoreRepeat = function (value) {
    this.ignoredRepeats.add(repeatKey(value));
    this._dispatch("configure", { ignoredRepeats: Array.from(this.ignoredRepeats) });
  };

  Checker.prototype.unignoreRepeat = function (value) {
    this.ignoredRepeats.delete(repeatKey(value));
    this._dispatch("configure", { ignoredRepeats: Array.from(this.ignoredRepeats) });
  };

  Checker.prototype.ignoreOriginSuggestion = function (word) {
    var lower = spellingKey(word);
    if (lower) {
      this.ignoredOriginSuggestions.add(lower);
      this._dispatch("configure", {
        ignoredOriginSuggestions: Array.from(this.ignoredOriginSuggestions),
      });
    }
  };

  Checker.prototype.isNotRare = function (norm) {
    return this.notRareWords.has(pluralKey(norm));
  };

  Checker.prototype.isRepeatExempt = function (norm) {
    var key = pluralKey(norm);
    return this.repeatExemptWords.has(key) || this.notRareWords.has(key);
  };

  Checker.prototype.loadNotRareWords = function () {
    var stored = this._readStore(this.notRareStorageKey, []);
    var self = this;
    this.notRareWords = new Set();
    if (Array.isArray(stored)) {
      stored.forEach(function (w) {
        var key = pluralKey(normWord(String(w)));
        if (key) self.notRareWords.add(key);
      });
    }
    if (this._handle) {
      this._dispatch("configure", { notRareWords: Array.from(this.notRareWords) });
    }
  };

  Checker.prototype.saveNotRareWords = function () {
    this._writeStore(this.notRareStorageKey, Array.from(this.notRareWords).sort());
  };

  Checker.prototype.markNotRare = function (word) {
    var key = pluralKey(normWord(String(word)));
    this.notRareWords.add(key);
    this.saveNotRareWords();
    this._dispatch("configure", { notRareWords: Array.from(this.notRareWords) });
    this._queueSync("notRareAdd", "notRareRemove", key);
    this._emitTelemetry({ kind: "dict_not_rare", before_word: key, after_word: key });
  };

  Checker.prototype.unmarkNotRare = function (word) {
    var key = pluralKey(normWord(String(word)));
    this.notRareWords.delete(key);
    this.saveNotRareWords();
    this._dispatch("configure", { notRareWords: Array.from(this.notRareWords) });
    this._queueSync("notRareRemove", "notRareAdd", key);
  };

  Checker.prototype.listNotRareWords = function () {
    return Array.from(this.notRareWords).sort();
  };

  Checker.prototype.loadRepeatExemptWords = function () {
    var stored = this._readStore(this.repeatExemptStorageKey, []);
    var self = this;
    this.repeatExemptWords = new Set();
    if (Array.isArray(stored)) {
      stored.forEach(function (w) {
        var key = pluralKey(normWord(String(w)));
        if (key) self.repeatExemptWords.add(key);
      });
    }
    if (this._handle) {
      this._dispatch("configure", { repeatExemptWords: Array.from(this.repeatExemptWords) });
    }
  };

  Checker.prototype.saveRepeatExemptWords = function () {
    this._writeStore(this.repeatExemptStorageKey, Array.from(this.repeatExemptWords).sort());
  };

  Checker.prototype.markRepeatExempt = function (word) {
    var key = pluralKey(normWord(String(word)));
    if (!key) return;
    this.repeatExemptWords.add(key);
    this.saveRepeatExemptWords();
    this._dispatch("configure", { repeatExemptWords: Array.from(this.repeatExemptWords) });
  };

  Checker.prototype.unmarkRepeatExempt = function (word) {
    var key = pluralKey(normWord(String(word)));
    this.repeatExemptWords.delete(key);
    this.saveRepeatExemptWords();
    this._dispatch("configure", { repeatExemptWords: Array.from(this.repeatExemptWords) });
  };

  Checker.prototype.listRepeatExemptWords = function () {
    return Array.from(this.repeatExemptWords).sort();
  };

  Checker.prototype.loadPersonalTypos = function () {
    var stored = this._readStore(this.personalTyposStorageKey, {});
    this.personalTypos = {};
    if (stored && typeof stored === "object" && !Array.isArray(stored)) {
      Object.keys(stored).forEach(function (k) {
        var lk = spellingKey(k);
        var val = String(stored[k] || "").trim();
        if (lk && val && lk !== spellingKey(val)) this.personalTypos[lk] = val;
      }, this);
    }
    if (this._handle) {
      this._dispatch("configure", { personalTypos: this.personalTypos });
    }
  };

  Checker.prototype.savePersonalTypos = function () {
    this._writeStore(this.personalTyposStorageKey, this.personalTypos);
  };

  Checker.prototype.setPersonalTypo = function (wrong, right) {
    var lk = spellingKey(String(wrong || ""));
    var rv = String(right || "").trim();
    if (!lk || !rv || lk === spellingKey(rv)) return false;
    this.personalTypos[lk] = rv;
    this.savePersonalTypos();
    this._dispatch("configure", { personalTypos: this.personalTypos });
    return true;
  };

  Checker.prototype.removePersonalTypo = function (wrong) {
    var lk = spellingKey(String(wrong || ""));
    if (!Object.prototype.hasOwnProperty.call(this.personalTypos, lk)) return false;
    delete this.personalTypos[lk];
    this.savePersonalTypos();
    this._dispatch("configure", { personalTypos: this.personalTypos });
    return true;
  };

  Checker.prototype.listPersonalTypos = function () {
    return Object.assign({}, this.personalTypos);
  };

  Checker.prototype.loadSnippets = function () {
    var stored = this._readStore(this.snippetsStorageKey, []);
    this.snippets = [];
    if (Array.isArray(stored)) {
      stored.forEach(function (entry) {
        if (!entry || typeof entry !== "object") return;
        var trigger = String(entry.trigger || "").trim();
        var expansion = String(entry.expansion || "");
        if (!trigger || !expansion) return;
        this.snippets.push({
          trigger: trigger,
          triggerKey: spellingKey(trigger),
          expansion: expansion,
          isPrivate: entry.isPrivate !== false,
        });
      }, this);
    }
    if (this._handle) {
      this._dispatch("configure", {
        snippets: this.snippets.map(function (s) {
          return { trigger: s.trigger, expansion: s.expansion, isPrivate: s.isPrivate };
        }),
      });
    }
  };

  Checker.prototype.saveSnippets = function () {
    this._writeStore(this.snippetsStorageKey, this.snippets.map(function (s) {
      return { trigger: s.trigger, expansion: s.expansion, isPrivate: s.isPrivate };
    }));
  };

  Checker.prototype.setSnippet = function (trigger, expansion, opts) {
    var cleanTrigger = String(trigger || "").trim();
    var cleanExp = String(expansion || "");
    if (!cleanTrigger || !cleanExp) return false;
    var key = spellingKey(cleanTrigger);
    var isPrivate = !(opts && opts.isPrivate === false);
    this.snippets = this.snippets.filter(function (s) { return s.triggerKey !== key; });
    this.snippets.push({
      trigger: cleanTrigger,
      triggerKey: key,
      expansion: cleanExp,
      isPrivate: isPrivate,
    });
    this.saveSnippets();
    this._dispatch("configure", {
      snippets: this.snippets.map(function (s) {
        return { trigger: s.trigger, expansion: s.expansion, isPrivate: s.isPrivate };
      }),
    });
    return true;
  };

  Checker.prototype.removeSnippet = function (trigger) {
    var key = spellingKey(String(trigger || "").trim());
    var before = this.snippets.length;
    this.snippets = this.snippets.filter(function (s) { return s.triggerKey !== key; });
    if (this.snippets.length !== before) {
      this.saveSnippets();
      this._dispatch("configure", {
        snippets: this.snippets.map(function (s) {
          return { trigger: s.trigger, expansion: s.expansion, isPrivate: s.isPrivate };
        }),
      });
      return true;
    }
    return false;
  };

  Checker.prototype.listSnippets = function () {
    return this.snippets.map(function (s) {
      return { trigger: s.trigger, expansion: s.expansion, isPrivate: s.isPrivate };
    });
  };

  Checker.prototype.matchSnippets = function (prefix, opts) {
    return this._dispatch("matchSnippets", {
      prefix: String(prefix || ""),
      allowPrivate: !(opts && opts.allowPrivate === false),
    });
  };

  Checker.prototype.loadIgnoredWords = function () {
    var stored = this._readStore(this.ignoreStorageKey, []);
    this.ignoredWords = new Set(Array.isArray(stored) ? stored.map(spellingKey).filter(Boolean) : []);
    if (this._handle) {
      this._dispatch("configure", { ignoredWords: Array.from(this.ignoredWords) });
    }
  };

  Checker.prototype.saveIgnoredWords = function () {
    this._writeStore(this.ignoreStorageKey, Array.from(this.ignoredWords).sort());
  };

  Checker.prototype.ignoreWord = function (word) {
    var key = spellingKey(String(word));
    this.ignoredWords.add(key);
    this.saveIgnoredWords();
    this._dispatch("configure", { ignoredWords: Array.from(this.ignoredWords) });
    this._queueSync("ignoreAdd", "ignoreRemove", key);
    this._emitTelemetry({ kind: "dict_ignore", before_word: key, after_word: key });
  };

  Checker.prototype.unignoreWord = function (word) {
    var key = spellingKey(String(word));
    this.ignoredWords.delete(key);
    this.saveIgnoredWords();
    this._dispatch("configure", { ignoredWords: Array.from(this.ignoredWords) });
    this._queueSync("ignoreRemove", "ignoreAdd", key);
    this._emitTelemetry({ kind: "dict_unignore", before_word: key, after_word: key });
  };

  Checker.prototype.unignoreAll = function () {
    var prev = Array.from(this.ignoredWords);
    this.ignoredWords.clear();
    this.saveIgnoredWords();
    this._dispatch("configure", { ignoredWords: [] });
    if (this.remote && prev.length) {
      var q = this._readSyncQueue();
      prev.forEach(function (w) {
        q.ignoreAdd = q.ignoreAdd.filter(function (x) { return x !== w; });
        if (q.ignoreRemove.indexOf(w) === -1) q.ignoreRemove.push(w);
      });
      this._writeStore(this.syncQueueKey, q);
      this.syncRemote();
    }
  };

  Checker.prototype.listIgnoredWords = function () {
    return Array.from(this.ignoredWords).sort();
  };

  Checker.prototype.loadCustomDict = function () {
    var stored = this._readStore(this.storageKey, []);
    this.customWords = new Set(Array.isArray(stored) ? stored.map(spellingKey).filter(Boolean) : []);
    if (this._handle) {
      this._dispatch("configure", { customWords: Array.from(this.customWords) });
    }
  };

  Checker.prototype.saveCustomDict = function () {
    this._writeStore(this.storageKey, Array.from(this.customWords).sort());
  };

  Checker.prototype.loadPersonalStyle = function () {
    var stored = this._readStore(this.personalStyleStorageKey, null);
    if (stored && typeof stored === "object") {
      var check = _wasmDispatchOn(this._requireAlive(), 0, "validatePersonalStyle", { bundle: stored });
      if (check.valid) {
        this.personalStyle = Object.assign({ schemaVersion: 1 }, stored);
      }
    }
  };

  Checker.prototype.setPersonalStyle = function (bundle, opts) {
    var normalized = Object.assign({
      schemaVersion: 1,
      customWords: [],
      personalTypos: [],
      shorthands: [],
      preferredForms: [],
      consistencyRules: [],
    }, bundle);
    this._dispatch("configure", { personalStyle: normalized });
    this.personalStyle = normalized;
    if (!opts || opts.persist !== false) {
      this._writeStore(this.personalStyleStorageKey, this.personalStyle);
    }
    return this.personalStyle;
  };

  Checker.prototype.getPersonalStyle = function () {
    return Object.assign({}, this.personalStyle);
  };

  Checker.prototype.addCustomWord = function (word) {
    var key = spellingKey(String(word));
    this.customWords.add(key);
    this.saveCustomDict();
    this._dispatch("configure", { customWords: Array.from(this.customWords) });
    this._queueSync("add", "remove", key);
    this._emitTelemetry({ kind: "dict_add", before_word: key, after_word: key });
  };

  Checker.prototype.removeCustomWord = function (word) {
    var key = spellingKey(String(word));
    this.customWords.delete(key);
    this.saveCustomDict();
    this._dispatch("configure", { customWords: Array.from(this.customWords) });
    this._queueSync("remove", "add", key);
  };

  Checker.prototype.listCustomWords = function () {
    return Array.from(this.customWords).sort();
  };

  Checker.prototype.importWords = function (words) {
    var self = this;
    var addedWords = [];
    (words || []).forEach(function (w) {
      var lower = spellingKey(String(w));
      if (lower && !self.customWords.has(lower)) {
        self.customWords.add(lower);
        addedWords.push(lower);
      }
    });
    if (addedWords.length) {
      this.saveCustomDict();
      this._dispatch("configure", { customWords: Array.from(this.customWords) });
      if (this.remote) {
        var q = this._readSyncQueue();
        addedWords.forEach(function (w) {
          q.remove = q.remove.filter(function (x) { return x !== w; });
          if (q.add.indexOf(w) === -1) q.add.push(w);
        });
        this._writeStore(this.syncQueueKey, q);
        this.syncRemote();
      }
    }
    return addedWords.length;
  };

  // ---------- exclusion resolution & option serialization ----------

  Checker.prototype.excludedRanges = function (text, opts) {
    var src = (opts && opts.exclude !== undefined) ? opts.exclude : this.exclude;
    if (!src) return [];
    var ranges = [];
    if (typeof src === "function") {
      (src(text) || []).forEach(function (r) { ranges.push([r[0], r[1]]); });
    } else {
      src.forEach(function (re) {
        if (!re.global) {
          var single = re.exec(text);
          if (single && single[0].length) ranges.push([single.index, single.index + single[0].length]);
          return;
        }
        re.lastIndex = 0;
        var m;
        while ((m = re.exec(text)) !== null) {
          if (m[0].length === 0) {
            var cp = text.codePointAt(re.lastIndex);
            re.lastIndex += (cp !== undefined && cp > 0xFFFF) ? 2 : 1;
            continue;
          }
          ranges.push([m.index, m.index + m[0].length]);
        }
      });
    }
    ranges.sort(function (a, b) { return a[0] - b[0]; });
    var merged = [];
    ranges.forEach(function (r) {
      var last = merged[merged.length - 1];
      if (last && r[0] <= last[1]) {
        if (r[1] > last[1]) last[1] = r[1];
      } else {
        merged.push(r.slice());
      }
    });
    return merged;
  };

  Checker.prototype._serializeOpts = function (text, opts) {
    opts = opts || {};
    var out = {
      echoWindowWords: typeof opts.echoWindowWords === "number" ? opts.echoWindowWords : this.echoWindowWords,
      echoCommonRank: typeof opts.echoCommonRank === "number" ? opts.echoCommonRank : this.echoCommonRank,
      obscureRank: typeof opts.obscureRank === "number" ? opts.obscureRank : this.obscureRank,
    };
    if (opts.profile !== undefined) out.profile = opts.profile;
    if (opts.rules) out.rules = opts.rules;
    if (opts.checkers) out.checkers = opts.checkers;
    if (typeof opts.caret === "number") out.caret = opts.caret;
    if (typeof opts.includeFixes === "boolean") out.includeFixes = opts.includeFixes;
    if (typeof opts.force === "boolean") out.force = opts.force;
    if (Array.isArray(opts.originGroups)) out.originGroups = opts.originGroups;
    if (typeof text === "string") {
      var hasCustomExclude = opts.exclude !== undefined || this.exclude !== undefined;
      var effectiveExclude = opts.exclude !== undefined ? opts.exclude : this.exclude;
      if (effectiveExclude === null || opts.excludeMode === "none") {
        out.excludeMode = "none";
      } else if (hasCustomExclude) {
        // Host-supplied exclude replaces default core exclusions unless caller explicitly asks for excludeMode: "core".
        out.excludeMode = opts.excludeMode || "none";
        var customRanges = this.excludedRanges(text, opts);
        if (customRanges.length) {
          out.excludeRanges = customRanges;
        }
      } else {
        out.excludeMode = opts.excludeMode || "core";
      }
    }
    return out;
  };

  // ---------- Rust-backed analysis API ----------

  Checker.prototype.availableCheckers = function () {
    return this._dispatch("availableCheckers", {});
  };

  Checker.prototype.resolveCheckers = function (opts) {
    return this._dispatch("resolveCheckers", {
      opts: this._serializeOpts(null, opts),
    });
  };

  Checker.prototype.resolveRules = function (opts) {
    return this._dispatch("resolveRules", {
      opts: this._serializeOpts(null, opts),
    });
  };

  Checker.prototype.sectionRank = function (opts) {
    return this._dispatch("sectionRank", {
      opts: this._serializeOpts(null, opts),
    });
  };

  Checker.prototype.dictHas = function (word, opts) {
    this._syncVolatileToRust();
    return this._dispatch("dictHas", {
      word: String(word || ""),
      opts: opts ? this._serializeOpts(null, opts) : null,
    });
  };

  Checker.prototype.classify = function (word, opts) {
    this._syncVolatileToRust();
    return this._dispatch("classify", {
      word: String(word || ""),
      opts: opts ? this._serializeOpts(null, opts) : null,
    });
  };

  Checker.prototype.tokenOk = function (word, opts) {
    this._syncVolatileToRust();
    return this._dispatch("tokenOk", {
      word: String(word || ""),
      opts: opts ? this._serializeOpts(null, opts) : null,
    });
  };

  Checker.prototype.rankOf = function (norm) {
    var r = this._dispatch("rankOf", { norm: String(norm || "") });
    if (!r || !r.loaded) return null;
    return r.rank === null || r.rank === undefined ? Infinity : r.rank;
  };

  Checker.prototype.lmCost = function (prevLower, lower) {
    return this._dispatch("lmCost", {
      prev: prevLower || null,
      word: String(lower || ""),
    });
  };

  Checker.prototype.suggest = function (word, limit, opts) {
    this._syncVolatileToRust();
    return this._dispatch("suggest", {
      word: String(word || ""),
      limit: limit || 3,
      opts: opts ? this._serializeOpts(null, opts) : null,
    });
  };

  Checker.prototype.pickCorrection = function (word, opts) {
    this._syncVolatileToRust();
    return this._dispatch("pickCorrection", {
      word: String(word || ""),
      opts: opts ? this._serializeOpts(null, opts) : null,
    });
  };

  Checker.prototype.guessCorrection = function (word, opts) {
    return this.pickCorrection(word, opts);
  };

  Checker.prototype.pickRegionFix = function (left, right, opts) {
    this._syncVolatileToRust();
    return this._dispatch("pickRegionFix", {
      left: String(left || ""),
      right: String(right || ""),
      opts: opts ? this._serializeOpts(null, opts) : null,
    });
  };

  Checker.prototype.decodePhraseWindow = function (rawPhrase, opts) {
    this._syncVolatileToRust();
    opts = opts || {};
    return this._dispatch("decodePhraseWindow", {
      rawPhrase: String(rawPhrase || ""),
      leftContext: opts.leftContext || null,
      rightContext: opts.rightContext || null,
      maxCharEdits: typeof opts.maxCharEdits === "number" ? opts.maxCharEdits : 1,
      beamWidth: typeof opts.beamWidth === "number" ? opts.beamWidth : null,
      opts: opts.profile || opts.rules || opts.checkers ? this._serializeOpts(null, opts) : null,
    });
  };

  Checker.prototype.findProtectedSpans = function (text, opts) {
    this._syncVolatileToRust();
    return this._dispatch("findProtectedSpans", {
      text: String(text || ""),
      opts: this._serializeOpts(String(text || ""), opts),
    });
  };

  Checker.prototype.analyze = function (text, opts) {
    this._syncVolatileToRust();
    var str = String(text || "");
    return this._dispatch("analyze", {
      text: str,
      opts: this._serializeOpts(str, opts),
    });
  };

  Checker.prototype.nearestMisspellingBehind = function (text, caret, opts) {
    this._syncVolatileToRust();
    var str = String(text || "");
    return this._dispatch("nearestMisspellingBehind", {
      text: str,
      caret: caret,
      opts: this._serializeOpts(str, opts),
    });
  };

  Checker.prototype.localFix = function (text, opts) {
    this._syncVolatileToRust();
    var str = String(text || "");
    var cleanOpts = Object.assign({}, opts || {});
    delete cleanOpts.caret;
    return this._dispatch("localFix", {
      text: str,
      opts: this._serializeOpts(str, cleanOpts),
    });
  };

  Checker.prototype.capsStartCase = function (word, opts) {
    this._syncVolatileToRust();
    return this._dispatch("capsStartCase", {
      word: String(word || ""),
      opts: opts ? this._serializeOpts(null, opts) : null,
    });
  };

  Checker.prototype.capsObservations = function (text, opts) {
    this._syncVolatileToRust();
    var str = String(text || "");
    return this._dispatch("capsObservations", {
      text: str,
      opts: this._serializeOpts(str, opts),
    });
  };

  Checker.prototype.capsReport = function (text, opts) {
    this._syncVolatileToRust();
    var str = String(text || "");
    return this._dispatch("capsReport", {
      text: str,
      opts: this._serializeOpts(str, opts),
    });
  };

  Checker.prototype.capsChanges = function (text, styleId, opts) {
    this._syncVolatileToRust();
    var str = String(text || "");
    return this._dispatch("capsChanges", {
      text: str,
      styleId: String(styleId || ""),
      opts: this._serializeOpts(str, opts),
    });
  };

  Checker.prototype.applyCapsChanges = function (text, changes) {
    return this._dispatch("applyCapsChanges", {
      text: String(text || ""),
      changes: changes || [],
    });
  };

  Checker.prototype.convertCaps = function (text, styleId, opts) {
    this._syncVolatileToRust();
    var str = String(text || "");
    return this._dispatch("convertCaps", {
      text: str,
      styleId: String(styleId || ""),
      opts: this._serializeOpts(str, opts),
    });
  };

  Checker.prototype.capsDepartures = function (text, opts) {
    this._syncVolatileToRust();
    var str = String(text || "");
    return this._dispatch("capsDepartures", {
      text: str,
      opts: this._serializeOpts(str, opts),
    });
  };

  Checker.prototype.concordance = function (text, word, opts) {
    var str = String(text || "");
    return this._dispatch("concordance", {
      text: str,
      word: String(word || ""),
      opts: this._serializeOpts(str, opts),
    });
  };

  Checker.prototype.repetitionReport = function (text, opts) {
    this._syncVolatileToRust();
    opts = opts || {};
    var str = String(text || "");
    return this._dispatch("repetitionReport", {
      text: str,
      minLength: opts.minLength || 3,
      limit: opts.limit || 25,
      opts: this._serializeOpts(str, opts),
    });
  };

  Checker.prototype.wordOrigin = function (word) {
    return this._dispatch("wordOrigin", { word: String(word || "") });
  };

  Checker.prototype.angloSuggestions = function (word) {
    return this._dispatch("angloSuggestions", { word: String(word || "") });
  };

  Checker.prototype.originReport = function (text, opts) {
    this._syncVolatileToRust();
    var str = String(text || "");
    return this._dispatch("originReport", {
      text: str,
      opts: this._serializeOpts(str, opts),
    });
  };

  Checker.prototype.originMarks = function (text, opts, existingIssues) {
    this._syncVolatileToRust();
    var str = String(text || "");
    var spans = Array.isArray(existingIssues)
      ? existingIssues.map(function (it) { return [it.start, it.end]; })
      : null;
    return this._dispatch("originMarks", {
      text: str,
      opts: this._serializeOpts(str, opts),
      existingIssueSpans: spans,
    });
  };

  Checker.prototype.wordAncestry = function (word) {
    return this._dispatch("wordAncestry", { word: String(word || "") });
  };

  Checker.prototype.lookupSynonyms = function (word, opts) {
    opts = opts || {};
    return this._dispatch("lookupSynonyms", {
      word: String(word || ""),
      prevWord: opts.prevWord ? String(opts.prevWord) : "",
    });
  };

  Checker.prototype.loadThesaurus = function () {
    var self = this;
    if (!self._handle || !self._wasmInstance) {
      return Promise.reject(new Error("McPhee: checker has been destroyed"));
    }
    if (self.thesaurus) return Promise.resolve(self.thesaurus);
    if (self._thesaurusPromise) return self._thesaurusPromise;
    if (!self.thesaurusUrl) {
      return Promise.reject(new Error("McPhee: thesaurusUrl is not configured"));
    }
    var ownerInst = self._wasmInstance;
    var ownerHandle = self._handle;
    self._thesaurusPromise = fetch(self.thesaurusUrl).then(function (r) {
      if (!r.ok) {
        throw new Error("McPhee: failed to load thesaurus " + self.thesaurusUrl + " (HTTP " + r.status + ")");
      }
      return typeof r.arrayBuffer === "function"
        ? r.arrayBuffer().then(function (b) { return new Uint8Array(b); })
        : r.text().then(function (t) { return _utf8Encoder.encode(t); });
    }).then(function (bytes) {
      if (!self._handle || self._handle !== ownerHandle || self._wasmInstance !== ownerInst) {
        throw new Error("McPhee: checker was destroyed while loading thesaurus");
      }
      var res = _wasmLoadAssetOn(ownerInst.exports, ownerHandle, "thesaurus", bytes);
      self.stats.thesaurusRoots = res.roots || 0;
      self.stats.thesaurusVerbs = res.verbs || 0;
      self.thesaurus = {
        roots: { size: res.roots || 0 },
        verbs: { size: res.verbs || 0 },
      };
      return self.thesaurus;
    }).catch(function (err) {
      self._thesaurusPromise = null;
      throw err;
    });
    return self._thesaurusPromise;
  };

  // ---------- DOM undo-preserving edit actions ----------

  Checker.prototype.applyNearestBackwardFix = function (textarea, opts) {
    if (textarea.readOnly || textarea.disabled
      || textarea.selectionStart !== textarea.selectionEnd) return { applied: false };
    var analyzeOpts = Object.assign({}, opts || {});
    delete analyzeOpts.caret;
    var caret = textarea.selectionStart;
    var text = textarea.value;
    if (rangeCursor(this.excludedRanges(text, analyzeOpts))(caret)) return { applied: false };
    var issue = this.nearestMisspellingBehind(text, caret, analyzeOpts);
    if (!issue) return { applied: false };
    var span = null;
    if (issue.regionFix) {
      if (issue.regionFix.automatic) span = issue.regionFix;
    } else if (issue.contextFix && issue.contextFix.automatic) {
      span = issue.contextFix;
    } else {
      var correction = this.pickCorrection(issue.value, analyzeOpts);
      if (correction) span = { start: issue.start, end: issue.end, to: correction };
    }
    if (!span) return { applied: false, issue: issue };
    var applied = applyEdits(textarea, [span]);
    var fromText = text.slice(span.start, span.end);
    if (applied) {
      this._emitTelemetry({
        kind: "backward_fix_accepted",
        before_word: fromText,
        after_word: span.to,
        context_before: text.slice(Math.max(0, span.start - 64), span.start),
        context_after: text.slice(span.end, Math.min(text.length, span.end + 64)),
        offered: [span.to],
        chosen_rank: 0,
      });
    }
    return { applied: applied, from: fromText, to: span.to, offset: span.start };
  };

  Checker.prototype.applyFixes = function (textarea, opts) {
    var fix = this.localFix(textarea.value, opts);
    fix.applied = applyEdits(textarea, fix.edits);
    return fix;
  };

  Checker.prototype.applyWordReplacement = function (textarea, word, replacement, opts) {
    var analyzeOpts = Object.assign({}, opts || {}, { includeFixes: false });
    delete analyzeOpts.caret;
    var edits = this.analyze(textarea.value, analyzeOpts).filter(function (issue) {
      return (issue.kind === "word" || issue.kind === "culture") && issue.value === word;
    }).map(function (issue) {
      return { start: issue.start, end: issue.end, to: replacement };
    });
    return applyEdits(textarea, edits);
  };

  Checker.prototype.applyOriginReplacement = function (textarea, wordKey, replacement, opts) {
    var text = textarea.value;
    var targetKey = spellingKey(wordKey);
    var excluded = rangeCursor(this.excludedRanges(text, opts));
    var edits = [];
    WORD_RE.lastIndex = 0;
    var m;
    while ((m = WORD_RE.exec(text)) !== null) {
      var start = m.index;
      var end = start + m[0].length;
      if (excluded(start, end)) continue;
      if (spellingKey(m[0]) !== targetKey) continue;
      edits.push({ start: start, end: end, to: correctionStyle(m[0], replacement) });
    }
    return applyEdits(textarea, edits);
  };

  // ---------- async factory ----------

  function fetchBytes(url) {
    return fetch(url).then(function (r) {
      if (!r.ok) throw new Error("McPhee: failed to load " + url + " (HTTP " + r.status + ")");
      if (typeof r.arrayBuffer === "function") {
        return r.arrayBuffer().then(function (b) { return new Uint8Array(b); });
      }
      return r.text().then(function (t) { return _utf8Encoder.encode(t); });
    });
  }

  function create(options) {
    if (!options || !options.affUrl || !options.dicUrl) {
      return Promise.reject(new Error("McPhee.create requires { affUrl, dicUrl }"));
    }
    if (!!options.affUrl2026 !== !!options.dicUrl2026) {
      return Promise.reject(new Error("McPhee.create requires both affUrl2026 and dicUrl2026 when configuring the 2026 dictionary"));
    }
    var loads = [
      initWasm(options),
      fetchBytes(options.affUrl),
      fetchBytes(options.dicUrl),
    ];
    var idx2026 = -1;
    var idxFreq = -1;
    var idxBigrams = -1;
    var idxOrigins = -1;
    var idxNames = -1;
    if (options.affUrl2026 && options.dicUrl2026) {
      idx2026 = loads.length;
      loads.push(fetchBytes(options.affUrl2026), fetchBytes(options.dicUrl2026));
    }
    if (options.freqUrl) {
      idxFreq = loads.length;
      loads.push(fetchBytes(options.freqUrl));
    }
    if (options.bigramUrl) {
      idxBigrams = loads.length;
      loads.push(fetchBytes(options.bigramUrl));
    }
    if (options.originsUrl) {
      idxOrigins = loads.length;
      loads.push(fetchBytes(options.originsUrl));
    }
    if (options.namesUrl) {
      idxNames = loads.length;
      loads.push(fetchBytes(options.namesUrl));
    }
    return Promise.all(loads).then(function (parts) {
      var wasmInstance = parts[0];
      var exports = wasmInstance.exports;
      var handle = exports.mcphee_create() >>> 0;
      if (!handle) {
        throw new Error("McPhee: failed to allocate WASM engine handle");
      }
      try {
        _wasmLoadDictOn(exports, handle, false, parts[1], parts[2]);
        if (idx2026 >= 0) {
          _wasmLoadDictOn(exports, handle, true, parts[idx2026], parts[idx2026 + 1]);
        }
        if (idxFreq >= 0 && parts[idxFreq]) {
          _wasmLoadAssetOn(exports, handle, "freq", parts[idxFreq]);
        }
        if (idxBigrams >= 0 && parts[idxBigrams]) {
          _wasmLoadAssetOn(exports, handle, "bigrams", parts[idxBigrams]);
        }
        if (idxOrigins >= 0 && parts[idxOrigins]) {
          _wasmLoadAssetOn(exports, handle, "origins", parts[idxOrigins]);
        }
        if (idxNames >= 0 && parts[idxNames]) {
          _wasmLoadAssetOn(exports, handle, "names", parts[idxNames]);
        }
        if (typeof options.thesaurus === "string" && options.thesaurus) {
          _wasmLoadAssetOn(exports, handle, "thesaurus", _utf8Encoder.encode(options.thesaurus));
        }
        var stats = _wasmDispatchOn(exports, handle, "stats", {});
        var checker = new Checker(wasmInstance, handle, options, stats);
        if (checker.remote && options.autoSync !== false) {
          checker.syncRemote();
        }
        return checker;
      } catch (err) {
        exports.mcphee_destroy(handle);
        throw err;
      }
    });
  }
