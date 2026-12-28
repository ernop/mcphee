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
  var _wasmInstance = null;
  var _wasmInitPromise = null;
  var _wasmInitUrl = null;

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
    if (_wasmInstance) return Promise.resolve(_wasmInstance);
    var url = options.wasmUrl || _defaultWasmUrl;
    if (_wasmInitPromise && (_wasmInitUrl === url || !options.wasmUrl)) {
      return _wasmInitPromise;
    }
    _wasmInitUrl = url;
    _wasmInitPromise = _resolveWasmBytes(options.wasmUrl, options.wasmBytes).then(function (bytes) {
      return WebAssembly.instantiate(bytes, {});
    }).then(function (res) {
      _wasmInstance = res.instance || res;
      return _wasmInstance;
    }).catch(function (err) {
      _wasmInitPromise = null;
      throw err;
    });
    return _wasmInitPromise;
  }

  function _requireWasm() {
    if (!_wasmInstance) {
      throw new Error("McPhee: WASM engine is not initialized; await McPhee.create() or McPhee.initWasm() first");
    }
    return _wasmInstance.exports;
  }

  function _allocCopy(exports, bytes) {
    var len = bytes.length;
    var ptr = exports.mcphee_alloc(len);
    if (len > 0) {
      new Uint8Array(exports.memory.buffer, ptr, len).set(bytes);
    }
    return { ptr: ptr, len: len };
  }

  function _readOutString(exports, outPtr) {
    var outLen = exports.mcphee_result_len();
    var view = new Uint8Array(exports.memory.buffer, outPtr, outLen);
    return _utf8Decoder.decode(view);
  }

  function _wasmDispatch(handle, cmd, args) {
    var exports = _requireWasm();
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

  function _wasmLoadDict(handle, is2026, affBytes, dicBytes) {
    var exports = _requireWasm();
    var aff = _allocCopy(exports, affBytes);
    var dic = _allocCopy(exports, dicBytes);
    try {
      return exports.mcphee_load_dict(handle, is2026 ? 1 : 0, aff.ptr, aff.len, dic.ptr, dic.len);
    } finally {
      exports.mcphee_dealloc(aff.ptr, aff.len);
      exports.mcphee_dealloc(dic.ptr, dic.len);
    }
  }

  function _wasmLoadAsset(handle, kind, dataBytes) {
    var exports = _requireWasm();
    var kindBytes = _utf8Encoder.encode(kind);
    var kAlloc = _allocCopy(exports, kindBytes);
    var dAlloc = _allocCopy(exports, dataBytes);
    var outPtr;
    try {
      outPtr = exports.mcphee_load_asset(handle, kAlloc.ptr, kAlloc.len, dAlloc.ptr, dAlloc.len);
    } finally {
      exports.mcphee_dealloc(kAlloc.ptr, kAlloc.len);
      exports.mcphee_dealloc(dAlloc.ptr, dAlloc.len);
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
      return _wasmDispatch(0, "validatePersonalStyle", { bundle: bundle });
    },
    findQuotedSpans: function (text) {
      return _wasmDispatch(0, "findQuotedSpans", { text: String(text || "") });
    },
    preserveCase: function (observed, replacement) {
      return _wasmDispatch(0, "preserveStyleCase", {
        observed: String(observed || ""),
        replacement: String(replacement || ""),
      });
    },
  };

  // ---------- Checker facade (state + storage + sync in JS; analysis in Rust WASM) ----------

  function Checker(handle, options, stats) {
    options = options || {};
    stats = stats || {};
    this._handle = handle;
    this.storage = options.storage && typeof options.storage.load === "function"
      && typeof options.storage.save === "function"
      ? options.storage
      : { load: readStorageJson, save: writeStorageJson };
    this.storageKey = options.customDictStorageKey || "mcphee_custom_dict";
    this.extraWords = new Set((options.extraWords || []).map(spellingKey));
    this._lastExtraSig = "";
    this.cultureWords = new Set((options.cultureWords || []).map(spellingKey));
    this.exclude = options.exclude || null;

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

    // Compatibility no-op caches for callers like extension storage reloaders.
    this.suggestionCache = { clear: function () {} };
    this.edit1Cache = { clear: function () {} };

    if (options.personalStyle && typeof options.personalStyle === "object") {
      this.setPersonalStyle(options.personalStyle, { persist: false });
    }
    this._syncAllToRust();
  }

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
    _wasmDispatch(this._handle, "configure", cfg);
  };

  Checker.prototype._syncVolatileToRust = function () {
    var extraArr = Array.from(this.extraWords).sort();
    var sig = extraArr.join("\u0000");
    if (sig !== this._lastExtraSig) {
      this._lastExtraSig = sig;
      _wasmDispatch(this._handle, "configure", { extraWords: extraArr });
    }
  };

  Checker.prototype.destroy = function () {
    if (this._handle && _wasmInstance) {
      _wasmInstance.exports.mcphee_destroy(this._handle);
      this._handle = 0;
    }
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

  Checker.prototype._applyRemoteState = function (data) {
    if (!data || typeof data !== "object") return false;
    var changed = false;
    if (Array.isArray(data.words)) {
      var nextWords = new Set(data.words.map(spellingKey).filter(Boolean));
      if (nextWords.size !== this.customWords.size
        || Array.from(nextWords).some(function (w) { return !this.customWords.has(w); }, this)) {
        this.customWords = nextWords;
        this.saveCustomDict();
        changed = true;
      }
    }
    if (Array.isArray(data.ignored)) {
      var nextIgnored = new Set(data.ignored.map(spellingKey).filter(Boolean));
      if (nextIgnored.size !== this.ignoredWords.size
        || Array.from(nextIgnored).some(function (w) { return !this.ignoredWords.has(w); }, this)) {
        this.ignoredWords = nextIgnored;
        this.saveIgnoredWords();
        changed = true;
      }
    }
    if (Array.isArray(data.notRare)) {
      var nextNotRare = new Set(data.notRare.map(function (w) { return pluralKey(normWord(w)); }).filter(Boolean));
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

  Checker.prototype.syncRemote = function () {
    if (!this.remote || !this.remote.url || typeof fetch !== "function") {
      return Promise.resolve({ ok: false, skipped: true });
    }
    if (this._syncInFlight) return this._syncInFlight;
    var self = this;
    var queue = this._readSyncQueue();
    var hasQueue = !!(queue.add.length || queue.remove.length
      || queue.ignoreAdd.length || queue.ignoreRemove.length
      || queue.notRareAdd.length || queue.notRareRemove.length);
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
    var run = fetch(this.remote.url, fetchOpts).then(function (r) {
      if (!r.ok) throw new Error("HTTP " + r.status);
      return r.json();
    }).then(function (data) {
      var pendingAfter = 0;
      if (hasQueue) {
        var sub = subtractSyncedQueue(self._readSyncQueue(), queue);
        self._writeStore(self.syncQueueKey, sub.queue);
        pendingAfter = sub.remaining;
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
        if (missingWords.length || missingIgnored.length || missingNotRare.length) {
          var liveQ = self._readSyncQueue();
          missingWords.forEach(function (w) { if (liveQ.add.indexOf(w) === -1) liveQ.add.push(w); });
          missingIgnored.forEach(function (w) { if (liveQ.ignoreAdd.indexOf(w) === -1) liveQ.ignoreAdd.push(w); });
          missingNotRare.forEach(function (w) { if (liveQ.notRareAdd.indexOf(w) === -1) liveQ.notRareAdd.push(w); });
          self._writeStore(self.syncQueueKey, liveQ);
          self._syncInFlight = null;
          return self.syncRemote();
        }
      } else {
        self._writeStore(self.syncSeededKey, true);
        if (pendingAfter > 0) {
          self._syncInFlight = null;
          return self.syncRemote();
        }
        changed = self._applyRemoteState(data);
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
    _wasmDispatch(this._handle, "configure", { ignoredRepeats: Array.from(this.ignoredRepeats) });
  };

  Checker.prototype.ignoreOriginSuggestion = function (word) {
    var lower = spellingKey(word);
    if (lower) {
      this.ignoredOriginSuggestions.add(lower);
      _wasmDispatch(this._handle, "configure", {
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
      _wasmDispatch(this._handle, "configure", { notRareWords: Array.from(this.notRareWords) });
    }
  };

  Checker.prototype.saveNotRareWords = function () {
    this._writeStore(this.notRareStorageKey, Array.from(this.notRareWords).sort());
  };

  Checker.prototype.markNotRare = function (word) {
    var key = pluralKey(normWord(String(word)));
    this.notRareWords.add(key);
    this.saveNotRareWords();
    _wasmDispatch(this._handle, "configure", { notRareWords: Array.from(this.notRareWords) });
    this._queueSync("notRareAdd", "notRareRemove", key);
    this._emitTelemetry({ kind: "dict_not_rare", before_word: key, after_word: key });
  };

  Checker.prototype.unmarkNotRare = function (word) {
    var key = pluralKey(normWord(String(word)));
    this.notRareWords.delete(key);
    this.saveNotRareWords();
    _wasmDispatch(this._handle, "configure", { notRareWords: Array.from(this.notRareWords) });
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
      _wasmDispatch(this._handle, "configure", { repeatExemptWords: Array.from(this.repeatExemptWords) });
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
    _wasmDispatch(this._handle, "configure", { repeatExemptWords: Array.from(this.repeatExemptWords) });
  };

  Checker.prototype.unmarkRepeatExempt = function (word) {
    var key = pluralKey(normWord(String(word)));
    this.repeatExemptWords.delete(key);
    this.saveRepeatExemptWords();
    _wasmDispatch(this._handle, "configure", { repeatExemptWords: Array.from(this.repeatExemptWords) });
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
      _wasmDispatch(this._handle, "configure", { personalTypos: this.personalTypos });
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
    _wasmDispatch(this._handle, "configure", { personalTypos: this.personalTypos });
    return true;
  };

  Checker.prototype.removePersonalTypo = function (wrong) {
    var lk = spellingKey(String(wrong || ""));
    if (!Object.prototype.hasOwnProperty.call(this.personalTypos, lk)) return false;
    delete this.personalTypos[lk];
    this.savePersonalTypos();
    _wasmDispatch(this._handle, "configure", { personalTypos: this.personalTypos });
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
      _wasmDispatch(this._handle, "configure", {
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
    _wasmDispatch(this._handle, "configure", {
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
      _wasmDispatch(this._handle, "configure", {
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
    return _wasmDispatch(this._handle, "matchSnippets", {
      prefix: String(prefix || ""),
      allowPrivate: !(opts && opts.allowPrivate === false),
    });
  };

  Checker.prototype.loadIgnoredWords = function () {
    var stored = this._readStore(this.ignoreStorageKey, []);
    this.ignoredWords = new Set(Array.isArray(stored) ? stored.map(spellingKey).filter(Boolean) : []);
    if (this._handle) {
      _wasmDispatch(this._handle, "configure", { ignoredWords: Array.from(this.ignoredWords) });
    }
  };

  Checker.prototype.saveIgnoredWords = function () {
    this._writeStore(this.ignoreStorageKey, Array.from(this.ignoredWords).sort());
  };

  Checker.prototype.ignoreWord = function (word) {
    var key = spellingKey(String(word));
    this.ignoredWords.add(key);
    this.saveIgnoredWords();
    _wasmDispatch(this._handle, "configure", { ignoredWords: Array.from(this.ignoredWords) });
    this._queueSync("ignoreAdd", "ignoreRemove", key);
    this._emitTelemetry({ kind: "dict_ignore", before_word: key, after_word: key });
  };

  Checker.prototype.unignoreWord = function (word) {
    var key = spellingKey(String(word));
    this.ignoredWords.delete(key);
    this.saveIgnoredWords();
    _wasmDispatch(this._handle, "configure", { ignoredWords: Array.from(this.ignoredWords) });
    this._queueSync("ignoreRemove", "ignoreAdd", key);
    this._emitTelemetry({ kind: "dict_unignore", before_word: key, after_word: key });
  };

  Checker.prototype.unignoreAll = function () {
    var prev = Array.from(this.ignoredWords);
    this.ignoredWords.clear();
    this.saveIgnoredWords();
    _wasmDispatch(this._handle, "configure", { ignoredWords: [] });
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
      _wasmDispatch(this._handle, "configure", { customWords: Array.from(this.customWords) });
    }
  };

  Checker.prototype.saveCustomDict = function () {
    this._writeStore(this.storageKey, Array.from(this.customWords).sort());
  };

  Checker.prototype.loadPersonalStyle = function () {
    var stored = this._readStore(this.personalStyleStorageKey, null);
    if (stored && typeof stored === "object") {
      var check = PersonalStyle.validate(stored);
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
    _wasmDispatch(this._handle, "configure", { personalStyle: normalized });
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
    _wasmDispatch(this._handle, "configure", { customWords: Array.from(this.customWords) });
    this._queueSync("add", "remove", key);
    this._emitTelemetry({ kind: "dict_add", before_word: key, after_word: key });
  };

  Checker.prototype.removeCustomWord = function (word) {
    var key = spellingKey(String(word));
    this.customWords.delete(key);
    this.saveCustomDict();
    _wasmDispatch(this._handle, "configure", { customWords: Array.from(this.customWords) });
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
      _wasmDispatch(this._handle, "configure", { customWords: Array.from(this.customWords) });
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
          if (m[0].length === 0) { re.lastIndex++; continue; }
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
      out.excludeRanges = this.excludedRanges(text, opts);
    }
    return out;
  };

  // ---------- Rust-backed analysis API ----------

  Checker.prototype.availableCheckers = function () {
    return _wasmDispatch(this._handle, "availableCheckers", {});
  };

  Checker.prototype.resolveCheckers = function (opts) {
    return _wasmDispatch(this._handle, "resolveCheckers", {
      opts: this._serializeOpts(null, opts),
    });
  };

  Checker.prototype.resolveRules = function (opts) {
    return _wasmDispatch(this._handle, "resolveRules", {
      opts: this._serializeOpts(null, opts),
    });
  };

  Checker.prototype.sectionRank = function (opts) {
    return _wasmDispatch(this._handle, "sectionRank", {
      opts: this._serializeOpts(null, opts),
    });
  };

  Checker.prototype.dictHas = function (word, opts) {
    this._syncVolatileToRust();
    return _wasmDispatch(this._handle, "dictHas", {
      word: String(word || ""),
      opts: opts ? this._serializeOpts(null, opts) : null,
    });
  };

  Checker.prototype.classify = function (word, opts) {
    this._syncVolatileToRust();
    return _wasmDispatch(this._handle, "classify", {
      word: String(word || ""),
      opts: opts ? this._serializeOpts(null, opts) : null,
    });
  };

  Checker.prototype.tokenOk = function (word, opts) {
    this._syncVolatileToRust();
    return _wasmDispatch(this._handle, "tokenOk", {
      word: String(word || ""),
      opts: opts ? this._serializeOpts(null, opts) : null,
    });
  };

  Checker.prototype.rankOf = function (norm) {
    var r = _wasmDispatch(this._handle, "rankOf", { norm: String(norm || "") });
    if (!r || !r.loaded) return null;
    return r.rank === null || r.rank === undefined ? Infinity : r.rank;
  };

  Checker.prototype.lmCost = function (prevLower, lower) {
    return _wasmDispatch(this._handle, "lmCost", {
      prev: prevLower || null,
      word: String(lower || ""),
    });
  };

  Checker.prototype.suggest = function (word, limit, opts) {
    this._syncVolatileToRust();
    return _wasmDispatch(this._handle, "suggest", {
      word: String(word || ""),
      limit: limit || 3,
      opts: opts ? this._serializeOpts(null, opts) : null,
    });
  };

  Checker.prototype.pickCorrection = function (word, opts) {
    this._syncVolatileToRust();
    return _wasmDispatch(this._handle, "pickCorrection", {
      word: String(word || ""),
      opts: opts ? this._serializeOpts(null, opts) : null,
    });
  };

  Checker.prototype.guessCorrection = function (word, opts) {
    return this.pickCorrection(word, opts);
  };

  Checker.prototype.pickRegionFix = function (left, right, opts) {
    this._syncVolatileToRust();
    return _wasmDispatch(this._handle, "pickRegionFix", {
      left: String(left || ""),
      right: String(right || ""),
      opts: opts ? this._serializeOpts(null, opts) : null,
    });
  };

  Checker.prototype.decodePhraseWindow = function (rawPhrase, opts) {
    this._syncVolatileToRust();
    opts = opts || {};
    return _wasmDispatch(this._handle, "decodePhraseWindow", {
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
    return _wasmDispatch(this._handle, "findProtectedSpans", {
      text: String(text || ""),
      opts: this._serializeOpts(String(text || ""), opts),
    });
  };

  Checker.prototype.analyze = function (text, opts) {
    this._syncVolatileToRust();
    var str = String(text || "");
    return _wasmDispatch(this._handle, "analyze", {
      text: str,
      opts: this._serializeOpts(str, opts),
    });
  };

  Checker.prototype.nearestMisspellingBehind = function (text, caret, opts) {
    this._syncVolatileToRust();
    var str = String(text || "");
    return _wasmDispatch(this._handle, "nearestMisspellingBehind", {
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
    return _wasmDispatch(this._handle, "localFix", {
      text: str,
      opts: this._serializeOpts(str, cleanOpts),
    });
  };

  Checker.prototype.capsStartCase = function (word, opts) {
    this._syncVolatileToRust();
    return _wasmDispatch(this._handle, "capsStartCase", {
      word: String(word || ""),
      opts: opts ? this._serializeOpts(null, opts) : null,
    });
  };

  Checker.prototype.capsObservations = function (text, opts) {
    this._syncVolatileToRust();
    var str = String(text || "");
    return _wasmDispatch(this._handle, "capsObservations", {
      text: str,
      opts: this._serializeOpts(str, opts),
    });
  };

  Checker.prototype.capsReport = function (text, opts) {
    this._syncVolatileToRust();
    var str = String(text || "");
    return _wasmDispatch(this._handle, "capsReport", {
      text: str,
      opts: this._serializeOpts(str, opts),
    });
  };

  Checker.prototype.capsChanges = function (text, styleId, opts) {
    this._syncVolatileToRust();
    var str = String(text || "");
    return _wasmDispatch(this._handle, "capsChanges", {
      text: str,
      styleId: String(styleId || ""),
      opts: this._serializeOpts(str, opts),
    });
  };

  Checker.prototype.applyCapsChanges = function (text, changes) {
    return _wasmDispatch(this._handle, "applyCapsChanges", {
      text: String(text || ""),
      changes: changes || [],
    });
  };

  Checker.prototype.convertCaps = function (text, styleId, opts) {
    this._syncVolatileToRust();
    var str = String(text || "");
    return _wasmDispatch(this._handle, "convertCaps", {
      text: str,
      styleId: String(styleId || ""),
      opts: this._serializeOpts(str, opts),
    });
  };

  Checker.prototype.capsDepartures = function (text, opts) {
    this._syncVolatileToRust();
    var str = String(text || "");
    return _wasmDispatch(this._handle, "capsDepartures", {
      text: str,
      opts: this._serializeOpts(str, opts),
    });
  };

  Checker.prototype.concordance = function (text, word, opts) {
    var str = String(text || "");
    return _wasmDispatch(this._handle, "concordance", {
      text: str,
      word: String(word || ""),
      opts: this._serializeOpts(str, opts),
    });
  };

  Checker.prototype.repetitionReport = function (text, opts) {
    this._syncVolatileToRust();
    opts = opts || {};
    var str = String(text || "");
    return _wasmDispatch(this._handle, "repetitionReport", {
      text: str,
      minLength: opts.minLength || 3,
      limit: opts.limit || 25,
      opts: this._serializeOpts(str, opts),
    });
  };

  Checker.prototype.wordOrigin = function (word) {
    return _wasmDispatch(this._handle, "wordOrigin", { word: String(word || "") });
  };

  Checker.prototype.angloSuggestions = function (word) {
    return _wasmDispatch(this._handle, "angloSuggestions", { word: String(word || "") });
  };

  Checker.prototype.originReport = function (text, opts) {
    this._syncVolatileToRust();
    var str = String(text || "");
    return _wasmDispatch(this._handle, "originReport", {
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
    return _wasmDispatch(this._handle, "originMarks", {
      text: str,
      opts: this._serializeOpts(str, opts),
      existingIssueSpans: spans,
    });
  };

  Checker.prototype.wordAncestry = function (word) {
    return _wasmDispatch(this._handle, "wordAncestry", { word: String(word || "") });
  };

  Checker.prototype.lookupSynonyms = function (word, opts) {
    opts = opts || {};
    return _wasmDispatch(this._handle, "lookupSynonyms", {
      word: String(word || ""),
      prevWord: opts.prevWord ? String(opts.prevWord) : "",
    });
  };

  Checker.prototype.loadThesaurus = function () {
    var self = this;
    if (self.thesaurus) return Promise.resolve(self.thesaurus);
    if (self._thesaurusPromise) return self._thesaurusPromise;
    if (!self.thesaurusUrl) {
      return Promise.reject(new Error("McPhee: thesaurusUrl is not configured"));
    }
    self._thesaurusPromise = fetch(self.thesaurusUrl).then(function (r) {
      if (!r.ok) {
        throw new Error("McPhee: failed to load thesaurus " + self.thesaurusUrl + " (HTTP " + r.status + ")");
      }
      return typeof r.arrayBuffer === "function"
        ? r.arrayBuffer().then(function (b) { return new Uint8Array(b); })
        : r.text().then(function (t) { return _utf8Encoder.encode(t); });
    }).then(function (bytes) {
      var res = _wasmLoadAsset(self._handle, "thesaurus", bytes);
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
      var exports = parts[0].exports;
      var handle = exports.mcphee_create();
      _wasmLoadDict(handle, false, parts[1], parts[2]);
      if (idx2026 >= 0) {
        _wasmLoadDict(handle, true, parts[idx2026], parts[idx2026 + 1]);
      }
      if (idxFreq >= 0 && parts[idxFreq]) {
        _wasmLoadAsset(handle, "freq", parts[idxFreq]);
      }
      if (idxBigrams >= 0 && parts[idxBigrams]) {
        _wasmLoadAsset(handle, "bigrams", parts[idxBigrams]);
      }
      if (idxOrigins >= 0 && parts[idxOrigins]) {
        _wasmLoadAsset(handle, "origins", parts[idxOrigins]);
      }
      if (idxNames >= 0 && parts[idxNames]) {
        _wasmLoadAsset(handle, "names", parts[idxNames]);
      }
      if (typeof options.thesaurus === "string" && options.thesaurus) {
        _wasmLoadAsset(handle, "thesaurus", _utf8Encoder.encode(options.thesaurus));
      }
      var stats = _wasmDispatch(handle, "stats", {});
      var checker = new Checker(handle, options, stats);
      if (checker.remote && options.autoSync !== false) {
        checker.syncRemote();
      }
      return checker;
    });
  }
