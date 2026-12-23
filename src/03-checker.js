  // ---------- Checker core, dictionary sync, suggestions, and analysis ----------

  function Checker(dict, options, freqRank) {
    options = options || {};
    this.dict = dict;
    this.dicts = { primary: dict };
    if (options.dict2026) this.dicts.y2026 = options.dict2026;
    this.extraWords = new Set((options.extraWords || []).map(spellingKey));
    this.storage = options.storage && typeof options.storage.load === "function"
      && typeof options.storage.save === "function"
      ? options.storage
      : { load: readStorageJson, save: writeStorageJson };
    this.storageKey = options.customDictStorageKey || "mcphee_custom_dict";
    this.autofixMap = Object.assign({}, COMMON_TYPOS, options.autofixMap || {});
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
    this.personalStyle = { schemaVersion: 1, customWords: [], personalTypos: [], shorthands: [], preferredForms: [], consistencyRules: [] };
    this.loadPersonalStyle();
    if (options.personalStyle && typeof options.personalStyle === "object") {
      this.setPersonalStyle(options.personalStyle, { persist: false });
    }
    this.defaultProfile = options.profile && PROFILES[options.profile] ? options.profile : "standard";
    this.defaultRuleOverrides = options.rules || {};
    this.defaultCheckerOverrides = options.checkers || {};
    this.suggestionCache = new Map();
    this.edit1Cache = new Map();
    this._dictBuckets = new WeakMap();
    this.customWords = new Set();
    this.loadCustomDict();
    this._personalFormIndex = null;
    this._rebuildPersonalFormIndex();
    this.cultureWords = new Set((options.cultureWords || []).map(spellingKey));
    this.exclude = options.exclude || null;
    this.ignoreStorageKey = options.ignoreStorageKey || (this.storageKey + ":ignored");
    this.ignoredWords = new Set();
    this.loadIgnoredWords();
    this.freqRank = freqRank || null;
    this.bigrams = options.bigrams || null;
    var parsedNames = typeof options.commonNames === "string"
      ? parseCommonNames(options.commonNames)
      : (options.commonNames || { exact: new Set(), byLower: new Map() });
    this.commonNamesExact = parsedNames.exact || new Set();
    this.commonNamesByLower = parsedNames.byLower || new Map();
    this.origins = options.origins || null;
    this.thesaurusUrl = options.thesaurusUrl || null;
    this.thesaurus = typeof options.thesaurus === "string"
      ? parseThesaurus(options.thesaurus)
      : (options.thesaurus || null);
    this._thesaurusPromise = null;
    this.contextualSynonyms = typeof options.contextualSynonyms === "function"
      ? options.contextualSynonyms
      : null;
    this.ignoredOriginSuggestions = new Set();
    this.echoWindowWords = options.echoWindowWords || 50;
    this.echoCommonRank = options.echoCommonRank || 2000;
    this.obscureRank = options.obscureRank || 10000;
    this.ignoredRepeats = new Set();
    this.repeatExemptStorageKey = options.repeatExemptStorageKey || (this.storageKey + ":repeat_exempt");
    this.repeatExemptWords = new Set();
    this.loadRepeatExemptWords();
    this.notRareStorageKey = options.notRareStorageKey || (this.storageKey + ":notrare");
    this.notRareWords = new Set();
    this.loadNotRareWords();
    this.remote = options.remote && options.remote.url ? options.remote : null;
    this.syncQueueKey = (this.remote && this.remote.queueStorageKey) || (this.storageKey + ":sync_queue");
    this.syncSeededKey = (this.remote && this.remote.seededStorageKey) || (this.storageKey + ":sync_seeded");
    this.modality = options.modality || "web_editor";
    this.onTelemetry = typeof options.onTelemetry === "function" ? options.onTelemetry : null;
    this._syncInFlight = null;
    this._lastSpellDicts = null;
  }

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

  // ---------- personal word lists and optional remote hub sync ----------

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
      this.suggestionCache.clear();
      this.edit1Cache.clear();
    }
    return changed;
  };

  // Syncs customWords, ignoredWords, and notRareWords with the configured
  // remote dictionary hub. Initial seed runs only once before the first
  // successful sync so remote deletions on other devices are never resurrected;
  // in-flight local edits queued during a POST are preserved and flushed next.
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
      // On first-ever GET before this client has synced, union local-only words
      // upward once so pre-sync offline entries are not wiped.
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
          self.suggestionCache.clear();
          self.edit1Cache.clear();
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
          // Local mutations arrived while POST was in flight; flush them before
          // overwriting local sets with the pre-mutation server snapshot.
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

  Checker.prototype.ignoreRepeat = function (value) {
    this.ignoredRepeats.add(repeatKey(value));
  };

  Checker.prototype.isNotRare = function (norm) {
    return this.notRareWords.has(pluralKey(norm));
  };

  Checker.prototype.isRepeatExempt = function (norm) {
    var key = pluralKey(norm);
    return this.repeatExemptWords.has(key) || this.notRareWords.has(key);
  };

  // Returns the truthful corpus/morphological frequency rank without inventing
  // synthetic ranks for user exemptions (callers check isNotRare explicitly).
  Checker.prototype.rankOf = function (norm) {
    if (!this.freqRank) return null;
    var r = this.freqRank.get(norm);
    if (r === undefined) r = this.freqRank.get(pluralKey(norm));
    if (r === undefined && norm.indexOf("'") !== -1) {
      r = this.freqRank.get(norm.replace(/'/g, ""));
    }
    if (r === undefined || r > this.obscureRank) {
      // Check common English inflectional stems so everyday derived forms of
      // frequent words ("softened", "brightly") are not misread as obscure.
      var stems = originStemCandidates(norm);
      for (var i = 0; i < stems.length; i++) {
        var sr = this.freqRank.get(stems[i]);
        if (typeof sr === "number" && sr > 0) {
          var scaled = Math.round(sr * 2.5);
          if (r === undefined || scaled < r) r = scaled;
        }
      }
    }
    return r === undefined ? Infinity : r;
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
  };

  Checker.prototype.saveNotRareWords = function () {
    this._writeStore(this.notRareStorageKey, Array.from(this.notRareWords).sort());
  };

  Checker.prototype.markNotRare = function (word) {
    var key = pluralKey(normWord(String(word)));
    this.notRareWords.add(key);
    this.saveNotRareWords();
    this._queueSync("notRareAdd", "notRareRemove", key);
    this._emitTelemetry({ kind: "dict_not_rare", before_word: key, after_word: key });
  };

  Checker.prototype.unmarkNotRare = function (word) {
    var key = pluralKey(normWord(String(word)));
    this.notRareWords.delete(key);
    this.saveNotRareWords();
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
  };

  Checker.prototype.saveRepeatExemptWords = function () {
    this._writeStore(this.repeatExemptStorageKey, Array.from(this.repeatExemptWords).sort());
  };

  Checker.prototype.markRepeatExempt = function (word) {
    var key = pluralKey(normWord(String(word)));
    if (!key) return;
    this.repeatExemptWords.add(key);
    this.saveRepeatExemptWords();
  };

  Checker.prototype.unmarkRepeatExempt = function (word) {
    var key = pluralKey(normWord(String(word)));
    this.repeatExemptWords.delete(key);
    this.saveRepeatExemptWords();
  };

  Checker.prototype.listRepeatExemptWords = function () {
    return Array.from(this.repeatExemptWords).sort();
  };

  // ---------- cognitive personal misspellings (shared across media) ----------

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
  };

  Checker.prototype.savePersonalTypos = function () {
    this._writeStore(this.personalTyposStorageKey, this.personalTypos);
  };

  Checker.prototype.setPersonalTypo = function (wrong, right) {
    var lk = spellingKey(String(wrong || ""));
    var rv = String(right || "").trim();
    if (!lk || !rv || lk === spellingKey(rv)) return false;
    this.personalTypos[lk] = rv;
    this.suggestionCache.clear();
    this.edit1Cache.clear();
    this.savePersonalTypos();
    return true;
  };

  Checker.prototype.removePersonalTypo = function (wrong) {
    var lk = spellingKey(String(wrong || ""));
    if (!Object.prototype.hasOwnProperty.call(this.personalTypos, lk)) return false;
    delete this.personalTypos[lk];
    this.suggestionCache.clear();
    this.edit1Cache.clear();
    this.savePersonalTypos();
    return true;
  };

  Checker.prototype.listPersonalTypos = function () {
    return Object.assign({}, this.personalTypos);
  };

  Checker.prototype._lookupAutofix = function (lower) {
    if (Object.prototype.hasOwnProperty.call(this.personalTypos, lower)) {
      return { to: this.personalTypos[lower], source: "personal_typo" };
    }
    if (Object.prototype.hasOwnProperty.call(this.autofixMap, lower)) {
      return { to: this.autofixMap[lower], source: "common_typo" };
    }
    return null;
  };

  // ---------- personal snippets (explicit opt-in expansion, never leaked to page DOM or telemetry) ----------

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
    return true;
  };

  Checker.prototype.removeSnippet = function (trigger) {
    var key = spellingKey(String(trigger || "").trim());
    var before = this.snippets.length;
    this.snippets = this.snippets.filter(function (s) { return s.triggerKey !== key; });
    if (this.snippets.length !== before) {
      this.saveSnippets();
      return true;
    }
    return false;
  };

  Checker.prototype.listSnippets = function () {
    return this.snippets.map(function (s) {
      return { trigger: s.trigger, expansion: s.expansion, isPrivate: s.isPrivate };
    });
  };

  // Explicit prefix matching for trusted UI chrome only (never auto-inserted
  // silently and never written into telemetry or host-page DOM attributes).
  Checker.prototype.matchSnippets = function (prefix, opts) {
    var key = spellingKey(String(prefix || "").trim());
    if (!key) return [];
    var allowPrivate = !(opts && opts.allowPrivate === false);
    return this.snippets.filter(function (s) {
      if (s.isPrivate && !allowPrivate) return false;
      return s.triggerKey === key || s.triggerKey.indexOf(key) === 0;
    }).sort(function (a, b) {
      var ea = a.triggerKey === key ? 0 : 1;
      var eb = b.triggerKey === key ? 0 : 1;
      return ea - eb || a.triggerKey.length - b.triggerKey.length || a.triggerKey.localeCompare(b.triggerKey);
    }).map(function (s) {
      return { trigger: s.trigger, expansion: s.expansion, isPrivate: s.isPrivate };
    });
  };

  Checker.prototype.loadIgnoredWords = function () {
    var stored = this._readStore(this.ignoreStorageKey, []);
    this.ignoredWords = new Set(Array.isArray(stored) ? stored.map(spellingKey).filter(Boolean) : []);
  };

  Checker.prototype.saveIgnoredWords = function () {
    this._writeStore(this.ignoreStorageKey, Array.from(this.ignoredWords).sort());
  };

  Checker.prototype.ignoreWord = function (word) {
    var key = spellingKey(String(word));
    this.ignoredWords.add(key);
    this.saveIgnoredWords();
    this._queueSync("ignoreAdd", "ignoreRemove", key);
    this._emitTelemetry({ kind: "dict_ignore", before_word: key, after_word: key });
  };

  Checker.prototype.unignoreWord = function (word) {
    var key = spellingKey(String(word));
    this.ignoredWords.delete(key);
    this.saveIgnoredWords();
    this._queueSync("ignoreRemove", "ignoreAdd", key);
    this._emitTelemetry({ kind: "dict_unignore", before_word: key, after_word: key });
  };

  Checker.prototype.unignoreAll = function () {
    var prev = Array.from(this.ignoredWords);
    this.ignoredWords.clear();
    this.saveIgnoredWords();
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
    if (this._personalFormIndex !== undefined) this._rebuildPersonalFormIndex();
  };

  Checker.prototype.saveCustomDict = function () {
    this._writeStore(this.storageKey, Array.from(this.customWords).sort());
  };

  Checker.prototype._rebuildPersonalFormIndex = function () {
    var ps = this.personalStyle || {};
    var mergedCustom = Array.isArray(ps.customWords) ? ps.customWords.slice() : [];
    var seen = new Set(mergedCustom.filter(isActiveStyleEntry).map(function (c) { return styleNorm(c.form); }));
    if (this.customWords) {
      this.customWords.forEach(function (w) {
        var norm = styleNorm(w);
        if (norm && !seen.has(norm)) {
          seen.add(norm);
          mergedCustom.push({ id: "cw:" + norm, form: w });
        }
      });
    }
    this._personalFormIndex = new PersonalFormIndex({
      schemaVersion: 1,
      customWords: mergedCustom,
      shorthands: ps.shorthands || [],
      preferredForms: ps.preferredForms || [],
      consistencyRules: ps.consistencyRules || [],
    });
  };

  Checker.prototype.loadPersonalStyle = function () {
    var stored = this._readStore(this.personalStyleStorageKey, null);
    if (stored && typeof stored === "object") {
      var check = validatePersonalStyle(stored);
      if (check.valid) {
        this.personalStyle = Object.assign({ schemaVersion: 1 }, stored);
      }
    }
  };

  Checker.prototype.setPersonalStyle = function (bundle, opts) {
    var check = validatePersonalStyle(bundle);
    if (!check.valid) {
      var msg = check.errors.map(function (e) { return e.code + ": " + e.message; }).join("; ");
      throw new Error("PERSONAL_STYLE_INVALID: " + msg);
    }
    this.personalStyle = Object.assign({
      schemaVersion: 1,
      customWords: [],
      personalTypos: [],
      shorthands: [],
      preferredForms: [],
      consistencyRules: [],
    }, bundle);
    this._rebuildPersonalFormIndex();
    if (!opts || opts.persist !== false) {
      this._writeStore(this.personalStyleStorageKey, this.personalStyle);
    }
    return this.personalStyle;
  };

  Checker.prototype.getPersonalStyle = function () {
    return Object.assign({}, this.personalStyle);
  };

  Checker.prototype.findProtectedSpans = function (text, opts) {
    var excludedList = this.excludedRanges(text, opts);
    return this._personalFormIndex.findProtectedSpans(text, excludedList);
  };

  Checker.prototype.addCustomWord = function (word) {
    var key = spellingKey(String(word));
    this.customWords.add(key);
    this._rebuildPersonalFormIndex();
    this.suggestionCache.clear();
    this.edit1Cache.clear();
    this.saveCustomDict();
    this._queueSync("add", "remove", key);
    this._emitTelemetry({ kind: "dict_add", before_word: key, after_word: key });
  };

  Checker.prototype.removeCustomWord = function (word) {
    var key = spellingKey(String(word));
    this.customWords.delete(key);
    this._rebuildPersonalFormIndex();
    this.suggestionCache.clear();
    this.edit1Cache.clear();
    this.saveCustomDict();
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
      this._rebuildPersonalFormIndex();
      this.suggestionCache.clear();
      this.edit1Cache.clear();
      this.saveCustomDict();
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

  // ---------- exclusion zones and checker resolution ----------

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

  Checker.prototype.availableCheckers = function () {
    var self = this;
    return CHECKER_CATALOG.filter(function (c) {
      if (c.optional) {
        if (c.dictId) return !!self.dicts[c.dictId];
        if (c.id === "origin") return !!self.origins;
      }
      return true;
    });
  };

  Checker.prototype.resolveCheckers = function (opts) {
    opts = opts || {};
    var profileName = this.defaultProfile || "standard";
    if (opts.profile) {
      if (!PROFILES[opts.profile]) throw new Error("McPhee: unknown profile '" + opts.profile + "'");
      profileName = opts.profile;
    }
    var has2026 = !!this.dicts.y2026;
    var overrides = {};
    var baseOver = this.defaultCheckerOverrides || {};
    var callOver = opts.checkers || {};
    Object.keys(baseOver).forEach(function (id) {
      overrides[id] = Object.assign({}, baseOver[id]);
    });
    Object.keys(callOver).forEach(function (id) {
      overrides[id] = Object.assign({}, overrides[id], callOver[id]);
      if (baseOver[id] && baseOver[id].params && callOver[id] && callOver[id].params) {
        overrides[id].params = Object.assign({}, baseOver[id].params, callOver[id].params);
      }
    });
    var ruleOverrides = opts.profile
      ? (opts.rules || {})
      : Object.assign({}, this.defaultRuleOverrides || {}, opts.rules || {});
    var self = this;
    return this.availableCheckers().map(function (c) {
      var enabled = !!c.profiles[profileName];
      if (c.id === "spell" && has2026) enabled = false;
      if (c.rule && Object.prototype.hasOwnProperty.call(ruleOverrides, c.rule)) {
        enabled = c.kind === "spell"
          ? enabled && !!ruleOverrides[c.rule]
          : !!ruleOverrides[c.rule];
      }
      var over = overrides[c.id] || {};
      if (typeof over.enabled === "boolean") enabled = over.enabled;
      var order = typeof over.order === "number" ? over.order : c.defaultOrder;
      var params = {};
      (c.params || []).forEach(function (p) {
        if (over.params && typeof over.params[p.key] === "number") params[p.key] = over.params[p.key];
        else if (typeof opts[p.key] === "number") params[p.key] = opts[p.key];
        else if (typeof self[p.key] === "number") params[p.key] = self[p.key];
        else params[p.key] = p.fallback;
      });
      return {
        id: c.id, kind: c.kind, dictId: c.dictId, rule: c.rule,
        label: c.label, enabled: enabled, order: order, params: params,
      };
    }).sort(function (a, b) { return a.order - b.order || a.id.localeCompare(b.id); });
  };

  function rulesFromCheckers(checkers) {
    var rules = { misspelled: false };
    checkers.forEach(function (c) {
      if (c.rule === "misspelled") {
        rules.misspelled = rules.misspelled || c.enabled;
      } else {
        rules[c.rule] = c.enabled;
      }
    });
    return rules;
  }

  Checker.prototype.resolveRules = function (opts) {
    return rulesFromCheckers(this.resolveCheckers(opts));
  };

  Checker.prototype.spellDictsOf = function (checkers) {
    var self = this;
    var dicts = [];
    checkers.forEach(function (c) {
      if (c.kind === "spell" && c.enabled && self.dicts[c.dictId]) {
        dicts.push(self.dicts[c.dictId]);
      }
    });
    return dicts;
  };

  Checker.prototype.spellDictsFor = function (opts) {
    return this.spellDictsOf(this.resolveCheckers(opts));
  };

  Checker.prototype._dictsFor = function (opts) {
    if (opts) return this.spellDictsFor(opts);
    if (this._lastSpellDicts && this._lastSpellDicts.length) return this._lastSpellDicts;
    return this.spellDictsFor({});
  };

  Checker.prototype.activeSpellDicts = function () {
    return this._dictsFor(null);
  };

  Checker.prototype._dictTag = function (dicts) {
    var self = this;
    return dicts.map(function (d) {
      var id = Object.keys(self.dicts).find(function (k) { return self.dicts[k] === d; });
      return id || d.dictionary || "";
    }).sort().join("|");
  };

  Checker.prototype._dictHas = function (word, dicts) {
    if (VOCAB_LOWER.has(word) || VOCAB_CASED_EXACT.has(word)) {
      return true;
    }
    if (this.commonNamesExact.has(word)) {
      return true;
    }
    for (var i = 0; i < dicts.length; i++) {
      if (dicts[i].check(word)) return true;
    }
    return false;
  };

  Checker.prototype.dictHas = function (word, opts) {
    return this._dictHas(word, this._dictsFor(opts));
  };

  // Section order follows enabled checkers; if every spell checker is disabled,
  // falls back to catalog order so rank stays defined.
  Checker.prototype.sectionRank = function (opts) {
    var rank = {};
    var resolved = this.resolveCheckers(opts);
    function keyFor(rule) {
      return rule === "obscureRepeat" ? "obscure"
        : rule === "sentenceCapitalization" ? "capitalization"
        : rule === "terminalPunctuation" ? "punctuation"
        : rule;
    }
    resolved.forEach(function (c, i) {
      if (!c.enabled) return;
      var key = keyFor(c.rule);
      if (rank[key] === undefined) rank[key] = typeof c.order === "number" ? c.order : i;
    });
    resolved.forEach(function (c, i) {
      var key = keyFor(c.rule);
      if (rank[key] === undefined) rank[key] = typeof c.order === "number" ? c.order : i;
    });
    return rank;
  };

  // ---------- word classification, suggestions, and space-error fixes ----------

  Checker.prototype._classify = function (word, dicts) {
    if (word.length <= 1 || /[\p{N}_]/u.test(word)) return "ok";
    var lower = spellingKey(word);
    if (this.customWords.has(lower) || this.extraWords.has(lower)) return "ok";
    if (Object.prototype.hasOwnProperty.call(this.personalTypos, lower)
      && (word === word.toLowerCase() || /^[A-Z][a-z'\u2019]+$/.test(word))) {
      return "misspelled";
    }
    var plain = word.normalize("NFC").replace(/\u2019/g, "'");
    if (this._dictHas(plain, dicts) || this._dictHas(lower, dicts)) return "ok";
    if (!/^[A-Za-z]+(?:['\u2019][A-Za-z]+)*$/.test(word)) return "unknown";
    if (/^[A-Z][a-z'\u2019]+$/.test(word) && this._lookupAutofix(lower)) return "misspelled";
    if (word !== word.toLowerCase()) return "unknown";
    if (Object.prototype.hasOwnProperty.call(VOCAB_CASED, lower)) return "unknown";
    if (lower.length >= 3 && (this._dictHas(plain.charAt(0).toUpperCase() + plain.slice(1), dicts)
      || this.commonNamesByLower.has(lower))) return "unknown";
    return "misspelled";
  };

  Checker.prototype.classify = function (word, opts) {
    return this._classify(word, this._dictsFor(opts));
  };

  // Strict real-word check for outputs of splits and region rewrites.
  // Only "a" and "I" are valid standalone one-letter English words.
  Checker.prototype._tokenOk = function (word, dicts) {
    if (!word) return false;
    var lower = spellingKey(word);
    if (lower.length === 1) return lower === "a" || lower === "i";
    if (!/^[A-Za-z]+(?:['\u2019][A-Za-z]+)*$/.test(word)) return false;
    if (this.customWords.has(lower) || this.extraWords.has(lower)) return true;
    var plain = word.replace(/\u2019/g, "'");
    if (this._dictHas(plain, dicts) || this._dictHas(lower, dicts)) return true;
    var pi = pronounIForm(lower);
    if (pi && this._dictHas(pi, dicts)) return true;
    return false;
  };

  Checker.prototype.tokenOk = function (word, opts) {
    return this._tokenOk(word, this._dictsFor(opts));
  };

  Checker.prototype._wordFreqCost = function (lower) {
    if (lower === "a" || lower === "i") return Math.log(4);
    var r = null;
    if (this.freqRank) {
      r = this.freqRank.get(lower);
      if (lower.indexOf("'") !== -1 && Object.prototype.hasOwnProperty.call(CONTRACTION_FREQ_RANK, lower)) {
        var cr = CONTRACTION_FREQ_RANK[lower];
        if (typeof r !== "number" || cr < r) r = cr;
      }
      if (r === undefined && lower.indexOf("'") !== -1) {
        r = this.freqRank.get(lower.replace(/'/g, ""));
      }
    } else if (lower.indexOf("'") !== -1 && Object.prototype.hasOwnProperty.call(CONTRACTION_FREQ_RANK, lower)) {
      r = CONTRACTION_FREQ_RANK[lower];
    }
    if (typeof r === "number" && r > 0) return Math.log(r + 1);
    if (STOPWORDS.has(lower)) return Math.log(50);
    return Math.log(50000);
  };

  Checker.prototype._candidateFreqCost = function (candKey) {
    if (candKey.indexOf(" ") === -1) return this._wordFreqCost(candKey);
    var parts = candKey.split(" ");
    var sum = 0;
    for (var i = 0; i < parts.length; i++) sum += this._wordFreqCost(parts[i]);
    // Modest prior favoring a single common word over an equally close split.
    return sum + 0.5 * (parts.length - 1);
  };

  // Missing-space splits of a single misspelled word: "ofthe" -> "of the",
  // "thecat" -> "the cat", "alot" -> "a lot", "iam" -> "I am".
  Checker.prototype._splitCandidates = function (lower, dicts) {
    if (lower.length < 3 || lower.length > MAX_SUGGEST_LENGTH) return [];
    if (!/^[a-z]+(?:'[a-z]+)*$/.test(lower)) return [];
    var twoWord = [];
    for (var i = 1; i < lower.length; i++) {
      var a = lower.slice(0, i);
      var b = lower.slice(i);
      if (!this._tokenOk(a, dicts) || !this._tokenOk(b, dicts)) continue;
      // Avoid noisy two-letter + two-letter splits when neither is common.
      var cost = this._wordFreqCost(a) + this._wordFreqCost(b);
      twoWord.push({ text: polishPronounI(a + " " + b), parts: [a, b], cost: cost, dist: 1 });
    }
    twoWord.sort(function (x, y) { return x.cost - y.cost || x.text.localeCompare(y.text); });
    if (twoWord.length) return twoWord;

    // 3-word missing-space runs ("intheend" -> "in the end", "attheend" -> "at the end")
    // only when all three pieces are common words and no 2-word split existed.
    if (lower.length >= 6 && lower.length <= 20) {
      var threeWord = [];
      var maxCommonCost = Math.log(2501);
      for (var p = 1; p < lower.length - 1; p++) {
        var w1 = lower.slice(0, p);
        if (!this._tokenOk(w1, dicts) || this._wordFreqCost(w1) > maxCommonCost) continue;
        for (var q = p + 1; q < lower.length; q++) {
          var w2 = lower.slice(p, q);
          var w3 = lower.slice(q);
          if (!this._tokenOk(w2, dicts) || !this._tokenOk(w3, dicts)) continue;
          if (this._wordFreqCost(w2) > maxCommonCost || this._wordFreqCost(w3) > maxCommonCost) continue;
          threeWord.push({
            text: polishPronounI(w1 + " " + w2 + " " + w3),
            parts: [w1, w2, w3],
            cost: this._wordFreqCost(w1) + this._wordFreqCost(w2) + this._wordFreqCost(w3),
            dist: 2,
          });
        }
      }
      threeWord.sort(function (x, y) { return x.cost - y.cost || x.text.localeCompare(y.text); });
      return threeWord;
    }
    return [];
  };

  // Direct edit-distance-1 generation (transpositions, deletions,
  // substitutions, and insertions) guarantees common words like "th" ->
  // "the" or "teh" -> "the" are found quickly without typo-js's expensive
  // edit-distance-2 search.
  Checker.prototype._editDistance1Words = function (lower, dicts) {
    if (!/^[a-z']+$/.test(lower) || lower.length > 12) return [];
    var tag = this._dictTag(dicts);
    var key = lower + "\u0000" + tag;
    var cached = this.edit1Cache.get(key);
    if (cached) return cached;

    var seen = new Set();
    var out = [];
    var self = this;
    function accept(cand) {
      if (!cand || cand === lower || seen.has(cand)) return;
      if (cand.length === 1 && cand !== "a" && cand !== "i") return;
      if (self._dictHas(cand, dicts) || self.customWords.has(cand) || self.extraWords.has(cand)) {
        seen.add(cand);
        out.push(cand);
        return;
      }
      var pi = pronounIForm(cand);
      if (pi && self._dictHas(pi, dicts)) {
        seen.add(cand);
        out.push(pi);
      }
    }

    var alpha = "abcdefghijklmnopqrstuvwxyz'";
    for (var t = 0; t < lower.length - 1; t++) {
      if (lower[t] === lower[t + 1]) continue;
      accept(lower.slice(0, t) + lower[t + 1] + lower[t] + lower.slice(t + 2));
    }
    for (var dIdx = 0; dIdx < lower.length; dIdx++) {
      var deleted = lower.slice(0, dIdx) + lower.slice(dIdx + 1);
      if (deleted.length >= 2) accept(deleted);
    }
    for (var rIdx = 0; rIdx < lower.length; rIdx++) {
      var pre = lower.slice(0, rIdx);
      var post = lower.slice(rIdx + 1);
      for (var aIdx = 0; aIdx < alpha.length; aIdx++) {
        var ch = alpha[aIdx];
        if (ch === lower[rIdx]) continue;
        accept(pre + ch + post);
      }
    }
    for (var iIdx = 0; iIdx <= lower.length; iIdx++) {
      var ipre = lower.slice(0, iIdx);
      var ipost = lower.slice(iIdx);
      for (var ia = 0; ia < alpha.length; ia++) {
        accept(ipre + alpha[ia] + ipost);
      }
    }
    if (this.edit1Cache.size >= 4000) this.edit1Cache.clear();
    this.edit1Cache.set(key, out);
    return out;
  };

  var MAX_INDEX_LENGTH = MAX_SUGGEST_LENGTH + 2;
  var _osaPrev2 = new Int32Array(MAX_INDEX_LENGTH + 1);
  var _osaPrev1 = new Int32Array(MAX_INDEX_LENGTH + 1);
  var _osaCurr = new Int32Array(MAX_INDEX_LENGTH + 1);

  function _wordBitmask(word) {
    var mask = 0;
    for (var i = 0; i < word.length; i++) {
      var c = word.charCodeAt(i);
      if (c >= 97 && c <= 122) mask |= (1 << (c - 97));
      else if (c === 39) mask |= (1 << 26);
    }
    return mask >>> 0;
  }

  function _popcount26(x) {
    x = x - ((x >>> 1) & 0x55555555);
    x = (x & 0x33333333) + ((x >>> 2) & 0x33333333);
    return (((x + (x >>> 4)) & 0x0f0f0f0f) * 0x01010101) >>> 24;
  }

  function _osaDistLe2(a, b) {
    var la = a.length;
    var lb = b.length;
    if (la - lb > 2 || lb - la > 2) return false;
    for (var j = 0; j <= lb; j++) _osaPrev1[j] = j;
    for (var i = 1; i <= la; i++) {
      _osaCurr[0] = i;
      var ai = a.charCodeAt(i - 1);
      var aPrev = i > 1 ? a.charCodeAt(i - 2) : -1;
      var rowMin = i;
      var jLo = i > 3 ? i - 3 : 1;
      var jHi = i + 3 < lb ? i + 3 : lb;
      if (jLo > 1) _osaCurr[jLo - 1] = 3;
      for (j = jLo; j <= jHi; j++) {
        var bj = b.charCodeAt(j - 1);
        var v = _osaPrev1[j] + 1;
        var ins = _osaCurr[j - 1] + 1;
        if (ins < v) v = ins;
        var sub = _osaPrev1[j - 1] + (ai === bj ? 0 : 1);
        if (sub < v) v = sub;
        if (i > 1 && j > 1 && ai === b.charCodeAt(j - 2) && aPrev === bj) {
          var tr = _osaPrev2[j - 2] + 1;
          if (tr < v) v = tr;
        }
        _osaCurr[j] = v;
        if (v < rowMin) rowMin = v;
      }
      if (jHi < lb) _osaCurr[jHi + 1] = 3;
      if (rowMin > 2) return false;
      for (j = 0; j <= lb; j++) {
        _osaPrev2[j] = _osaPrev1[j];
        _osaPrev1[j] = _osaCurr[j];
      }
    }
    return _osaPrev1[lb] <= 2;
  }

  function _buildDictIndex(dict) {
    var table = dict.dictionaryTable;
    var flags = dict.flags || {};
    var onlyCompFlag = flags.ONLYINCOMPOUND;
    var noSuggestFlag = flags.NOSUGGEST;
    var wordBuckets = [];
    var lowerBuckets = [];
    var maskBuckets = [];
    for (var b = 0; b <= MAX_INDEX_LENGTH; b++) {
      wordBuckets.push([]);
      lowerBuckets.push([]);
      maskBuckets.push([]);
    }
    var seen = new Set();
    var hasOwn = Object.prototype.hasOwnProperty;

    for (var raw in table) {
      if (!hasOwn.call(table, raw)) continue;
      var len = raw.length;
      if (len < 2 || len > MAX_INDEX_LENGTH) continue;
      var rules = table[raw];
      if (rules && rules.length) {
        if (noSuggestFlag && dict.hasFlag(raw, "NOSUGGEST")) continue;
        if (onlyCompFlag && !dict.checkExact(raw)) continue;
      }
      var low = raw.toLowerCase();
      if (seen.has(low)) continue;
      var mask = 0;
      var valid = true;
      for (var k = 0; k < len; k++) {
        var c = low.charCodeAt(k);
        if (c >= 97 && c <= 122) mask |= (1 << (c - 97));
        else if (c === 39) mask |= (1 << 26);
        else { valid = false; break; }
      }
      if (!valid) continue;
      var canonical = raw;
      if (raw !== low && hasOwn.call(table, low) && dict.checkExact(low)
        && !(noSuggestFlag && dict.hasFlag(low, "NOSUGGEST"))) {
        canonical = low;
      }
      seen.add(low);
      wordBuckets[len].push(canonical);
      lowerBuckets[len].push(low);
      maskBuckets[len].push(mask >>> 0);
    }

    var buckets = new Array(MAX_INDEX_LENGTH + 1);
    for (b = 0; b <= MAX_INDEX_LENGTH; b++) {
      buckets[b] = {
        words: wordBuckets[b],
        lowers: lowerBuckets[b],
        masks: Uint32Array.from(maskBuckets[b]),
      };
    }
    return buckets;
  }

  Checker.prototype._dictEditDistance2Words = function (dict, lower) {
    var out = [];
    var repTable = dict.replacementTable;
    if (repTable && repTable.length) {
      for (var r = 0; r < repTable.length; r++) {
        var repRule = repTable[r];
        if (lower.indexOf(repRule[0]) !== -1) {
          var replaced = lower.replace(repRule[0], repRule[1]);
          if (dict.check(replaced)) out.push(replaced);
        }
      }
    }
    if (lower.length < 2 || lower.length > MAX_SUGGEST_LENGTH || !/^[a-z']+$/.test(lower)) {
      return out;
    }
    var buckets = this._dictBuckets.get(dict);
    if (!buckets) {
      buckets = _buildDictIndex(dict);
      this._dictBuckets.set(dict, buckets);
    }
    var wm = _wordBitmask(lower);
    var lo = lower.length > 4 ? lower.length - 2 : 2;
    var hi = lower.length + 2 < MAX_INDEX_LENGTH ? lower.length + 2 : MAX_INDEX_LENGTH;
    for (var len = lo; len <= hi; len++) {
      var bucket = buckets[len];
      var words = bucket.words;
      var lowers = bucket.lowers;
      var masks = bucket.masks;
      for (var i = 0, n = words.length; i < n; i++) {
        var m = masks[i];
        if (_popcount26(wm & ~m) > 2 || _popcount26(m & ~wm) > 2) continue;
        if (_osaDistLe2(lower, lowers[i])) out.push(words[i]);
      }
    }
    return out;
  };

  Checker.prototype._suggest = function (word, limit, dicts) {
    if (word.length > MAX_SUGGEST_LENGTH) return [];
    var lower = spellingKey(word);
    var tag = this._dictTag(dicts);
    var key = word + "\u0000" + tag;
    if (!this.suggestionCache.has(key)) {
      var seen = new Set();
      var out = [];
      var self = this;

      function pushCandidate(cand) {
        if (!cand) return;
        var norm = spellingKey(cand);
        if (!norm || norm === lower || seen.has(norm)) return;
        if (norm.length === 1 && norm !== "a" && norm !== "i") return;
        seen.add(norm);
        out.push(cand);
      }

      var mappedEntry = this._lookupAutofix(lower);
      if (mappedEntry) {
        pushCandidate(mappedEntry.to);
      }

      this._editDistance1Words(lower, dicts).forEach(pushCandidate);

      dicts.forEach(function (d) {
        if (d && d.dictionaryTable) {
          self._dictEditDistance2Words(d, lower).forEach(pushCandidate);
        } else if (d && typeof d.suggest === "function") {
          (d.suggest(lower, 16) || []).forEach(pushCandidate);
        }
      });

      // Missing-space splits compete alongside single-word candidates.
      var splits = this._splitCandidates(lower, dicts);
      splits.slice(0, 4).forEach(function (sp) { pushCandidate(sp.text); });

      var mappedKey = mappedEntry ? spellingKey(mappedEntry.to) : null;

      out.sort(function (a, b) {
        var aa = spellingKey(a), bb = spellingKey(b);
        var ma = aa === mappedKey ? 0 : 1;
        var mb = bb === mappedKey ? 0 : 1;
        if (ma !== mb) return ma - mb;
        var da = editDistance(lower, aa);
        var db = editDistance(lower, bb);
        if (da !== db) return da - db;
        var fa = self._candidateFreqCost(aa);
        var fb = self._candidateFreqCost(bb);
        if (aa.indexOf(" ") === -1 && bb.indexOf(" ") === -1 && da === 1) {
          var qa = fa + (channelCost(lower, aa) - 4.5) * 0.5;
          var qb = fb + (channelCost(lower, bb) - 4.5) * 0.5;
          if (Math.abs(qa - qb) > 1e-9) return qa - qb;
        } else if (Math.abs(fa - fb) > 1e-9) {
          return fa - fb;
        }
        return sharedPrefixSuffixLength(lower, bb) - sharedPrefixSuffixLength(lower, aa)
          || a.localeCompare(b);
      });
      this.suggestionCache.set(key, out.map(function (s) {
        return polishPronounI(correctionStyle(word, s));
      }));
    }
    return this.suggestionCache.get(key).slice(0, limit || 3);
  };

  Checker.prototype.suggest = function (word, limit, opts) {
    return this._suggest(word, limit, this._dictsFor(opts));
  };

  // Automatic edits need stronger evidence than display ranking. Never guess on
  // an edit-distance tie among single-word dictionary candidates. When no
  // distance-1 single-word fix exists, an unambiguous missing-space split
  // ("ofthe" -> "of the", "thecat" -> "the cat") qualifies.
  Checker.prototype._pickCorrection = function (word, dicts) {
    if (this._classify(word, dicts) !== "misspelled") return null;
    var lower = spellingKey(word);
    var mappedEntry = this._lookupAutofix(lower);
    if (mappedEntry) {
      return mappedEntry.to ? correctionStyle(word, mappedEntry.to) : null;
    }
    var raw = this._suggest(word, 32, dicts) || [];
    var singleWords = raw.filter(function (s) {
      if (s.indexOf(" ") !== -1) return false;
      var plain = s.replace(/\u2019/g, "'");
      return /^(?:[a-z]+(?:'[a-z]+)*|I(?:'[a-z]+)+)$/.test(plain) && this._dictHas(plain, dicts);
    }, this);

    var bestSingle = Infinity;
    for (var i = 0; i < singleWords.length; i++) {
      bestSingle = Math.min(bestSingle, editDistance(lower, spellingKey(singleWords[i])));
    }

    var splits = this._splitCandidates(lower, dicts).filter(function (sp) { return sp.dist === 1; });
    var commonSplitCost = this.freqRank ? Math.log(2001) : Infinity;
    var commonSplits = splits.filter(function (sp) {
      return sp.parts.every(function (p) { return this._wordFreqCost(p) <= commonSplitCost; }, this);
    }, this);

    if (word.length >= 4 && bestSingle <= (word.length >= 5 ? 2 : 1)) {
      var tied = singleWords.filter(function (s) {
        return editDistance(lower, spellingKey(s)) === bestSingle;
      });
      if (tied.length === 1) {
        // A distance-1 single-word guess that competes with a very common
        // missing-space split ("thisis" -> "thesis" vs "this is", "aswell" ->
        // "swell" vs "as well") is ambiguous; leave it for the panel.
        if (bestSingle === 1 && commonSplits.length) return null;
        return correctionStyle(word, tied[0]);
      }
      // Distance-1 tie among single words is genuinely ambiguous (e.g. catt -> cat/cart).
      if (bestSingle === 1) return null;
    }

    // No single-word distance-1 fix: check unambiguous missing-space splits.
    if (splits.length) {
      var maxAutoWordCost = this.freqRank ? Math.log(15001) : Infinity;
      var good = splits.filter(function (sp) {
        return sp.parts.every(function (p) { return this._wordFreqCost(p) <= maxAutoWordCost; }, this);
      }, this);
      if (good.length === 1 && (bestSingle > 1 || word.length < 4)) {
        return polishPronounI(correctionStyle(word, good[0].text));
      }
      if (good.length >= 2 && bestSingle > 1 && (good[1].cost - good[0].cost) >= 4.0) {
        return polishPronounI(correctionStyle(word, good[0].text));
      }
    }
    return null;
  };

  Checker.prototype.pickCorrection = function (word, opts) {
    return this._pickCorrection(word, this._dictsFor(opts));
  };

  Checker.prototype.guessCorrection = function (word, opts) {
    return this._pickCorrection(word, this._dictsFor(opts));
  };

  // Unique distance-1 rewrite of two adjacent single-space tokens: join into
  // one dictionary word ("pro blem" -> "problem", "beauti ful" -> "beautiful")
  // or shift the space to yield two valid dictionary words ("i fi" -> "if I",
  // "thec at" -> "the cat", "th ecat" -> "the cat").
  Checker.prototype._pickRegionFix = function (left, right, dicts) {
    var original = left + " " + right;
    var concat = left + right;
    if (concat.length > MAX_SUGGEST_LENGTH) return null;
    var originalLower = spellingKey(original);
    var concatLower = spellingKey(concat);
    if (!/^[a-z']+$/.test(concatLower)) return null;
    var found = [];
    var seen = new Set();
    var self = this;

    function consider(candidate) {
      var key = spellingKey(candidate);
      if (key === originalLower || seen.has(key)) return;
      if (editDistance(originalLower, key) > 1) return;
      seen.add(key);
      found.push(candidate);
    }

    if (self._tokenOk(concatLower, dicts)) consider(concatLower);
    for (var i = 1; i < concatLower.length; i++) {
      var a = concatLower.slice(0, i);
      var b = concatLower.slice(i);
      if (self._tokenOk(a, dicts) && self._tokenOk(b, dicts)) consider(a + " " + b);
    }
    if (!found.length) return null;
    var chosen = null;
    if (found.length === 1) {
      chosen = found[0];
    } else {
      // If a single joined dictionary word competes with a shifted split,
      // prefer the joined word when both halves are short fragments; otherwise
      // pick by clear frequency margin only if one candidate dominates.
      var joined = found.filter(function (c) { return c.indexOf(" ") === -1; });
      if (joined.length === 1 && found.length === 2) {
        var other = found[0] === joined[0] ? found[1] : found[0];
        if (self._candidateFreqCost(joined[0]) + 1.0 < self._candidateFreqCost(other)) {
          chosen = joined[0];
        }
      }
      if (!chosen) return null;
    }
    var styled = /^[A-Z][a-z'\u2019]*$/.test(left)
      ? chosen.charAt(0).toUpperCase() + chosen.slice(1)
      : chosen;
    return polishPronounI(styled);
  };

  Checker.prototype.pickRegionFix = function (prev, miss, opts) {
    return this._pickRegionFix(prev, miss, this._dictsFor(opts));
  };

  function isStraySingleLetter(word) {
    return word.length === 1 && !/^[aAiI]$/.test(word);
  }

  // Examines single-space pairs around every misspelling — backward (prev, cur),
  // forward (cur, next), and both-misspelled (cur, next) — to catch extra-space
  // splits ("beauti ful" -> "beautiful", "toget her" -> "together", "abou t" ->
  // "about") and shifted spaces ("i fi" -> "if I", "thec at" -> "the cat",
  // "th ecat" -> "the cat") without overriding known single-word typos.
  Checker.prototype.attachRegionFixes = function (text, words, issues, dicts, typingSpan) {
    var byStart = new Map();
    for (var i = 0; i < issues.length; i++) {
      if (issues[i].kind === "word" && issues[i].classification === "misspelled") {
        if (typingSpan && issues[i].start >= typingSpan.start && issues[i].end <= typingSpan.end) continue;
        byStart.set(issues[i].start, issues[i]);
      }
    }
    if (!byStart.size) return;
    var self = this;

    function maybeAttach(issue, fix) {
      if (!issue || !fix) return;
      if (!issue.regionFix) { issue.regionFix = fix; return; }
      if (fix.automatic && !issue.regionFix.automatic) { issue.regionFix = fix; return; }
      if (fix.automatic === issue.regionFix.automatic
        && self._candidateFreqCost(spellingKey(fix.to)) < self._candidateFreqCost(spellingKey(issue.regionFix.to))) {
        issue.regionFix = fix;
      }
    }

    for (i = 0; i < words.length - 1; i++) {
      var left = words[i], right = words[i + 1];
      if (right.start !== left.end + 1 || text.charAt(left.end) !== " ") continue;
      var leftKey = spellingKey(left.value);
      var rightKey = spellingKey(right.value);
      if (this.ignoredWords.has(leftKey) || this.ignoredWords.has(rightKey)) continue;

      var leftMiss = left.cls === "misspelled" && byStart.has(left.start);
      var rightMiss = right.cls === "misspelled" && byStart.has(right.start);
      if (!leftMiss && !rightMiss) continue;

      // Never let a shifted space override an established common or personal typo (e.g. "to teh" -> "to the").
      if (leftMiss && this._lookupAutofix(leftKey)) continue;
      if (rightMiss && this._lookupAutofix(rightKey)) continue;

      if (leftMiss && rightMiss) {
        var bothTo = this._pickRegionFix(left.value, right.value, dicts);
        if (bothTo) {
          var bothFix = { start: left.start, end: right.end, to: bothTo, automatic: true, source: "region_pair" };
          maybeAttach(byStart.get(left.start), bothFix);
          maybeAttach(byStart.get(right.start), bothFix);
        }
      } else if (!leftMiss && rightMiss && left.cls === "ok") {
        var backTo = this._pickRegionFix(left.value, right.value, dicts);
        if (backTo) {
          var backAuto = spellingKey(left.value + " " + right.value) === "i fi"
            || isStraySingleLetter(left.value);
          maybeAttach(byStart.get(right.start), {
            start: left.start, end: right.end, to: backTo, automatic: backAuto, source: "region_pair",
          });
        }
      } else if (leftMiss && !rightMiss && right.cls === "ok") {
        var fwdTo = this._pickRegionFix(left.value, right.value, dicts);
        if (fwdTo) {
          var fwdAuto = isStraySingleLetter(right.value);
          maybeAttach(byStart.get(left.start), {
            start: left.start, end: right.end, to: fwdTo, automatic: fwdAuto, source: "region_pair",
          });
        }
      }
    }
  };

  // ---------- main analysis entry point ----------

  Checker.prototype.analyze = function (text, opts) {
    var checkers = this.resolveCheckers(opts);
    var rules = rulesFromCheckers(checkers);
    var dicts = this.spellDictsOf(checkers);
    this._lastSpellDicts = dicts;
    var params = {
      echoWindowWords: this.echoWindowWords,
      echoCommonRank: this.echoCommonRank,
      obscureRank: this.obscureRank,
    };
    checkers.forEach(function (c) {
      Object.keys(c.params || {}).forEach(function (k) { params[k] = c.params[k]; });
    });

    var issues = [];
    var words = [];
    var excludedList = this.excludedRanges(text, opts);
    var protectedSpans = this._personalFormIndex
      ? this._personalFormIndex.findProtectedSpans(text, excludedList)
      : [];
    var styleProfile = (opts && opts.profile && PROFILES[opts.profile]) ? opts.profile : this.defaultProfile;
    var styleIssues = this._personalFormIndex
      ? this._personalFormIndex.findStyleIssues(text, styleProfile, excludedList)
      : [];
    var tokenExcludedList = excludedList.slice();
    for (var psIdx = 0; psIdx < protectedSpans.length; psIdx++) {
      // Only exclude punctuated/non-standard forms (e.g. to', w/, w/o) from TOKEN_RE so plain
      // alphabetic custom words still participate in repetition and sentence-start checks.
      if (!/^[A-Za-z0-9_]+(?:['\u2019][A-Za-z0-9_]+)*$/.test(protectedSpans[psIdx].text)) {
        tokenExcludedList.push([protectedSpans[psIdx].start, protectedSpans[psIdx].end]);
      }
    }
    for (var siIdx = 0; siIdx < styleIssues.length; siIdx++) {
      tokenExcludedList.push([styleIssues[siIdx].start, styleIssues[siIdx].end]);
    }
    tokenExcludedList.sort(function (a, b) { return a[0] - b[0] || a[1] - b[1]; });
    var excluded = rangeCursor(tokenExcludedList);
    var capsObs = (rules.caps || rules.sentenceCapitalization)
      ? this._capsObservationsWithRanges(text, excludedList, dicts)
      : null;
    var starts = rules.sentenceCapitalization
      ? this._strictSentenceStarts(text, capsObs, excludedList)
      : null;

    TOKEN_RE.lastIndex = 0;
    var m;
    while ((m = TOKEN_RE.exec(text)) !== null) {
      if (excluded(m.index, m.index + m[0].length)) continue;
      if (m[1] !== undefined) {
        var cls = this._classify(m[1], dicts);
        words.push({ value: m[1], start: m.index, end: m.index + m[1].length, cls: cls });
        var lower = spellingKey(m[1]);
        if (this.ignoredWords.has(lower)) continue;
        var expected = null;
        if (rules.culture && m[1] === lower && !this.customWords.has(lower) && !this.extraWords.has(lower)) {
          expected = this.cultureWords.has(lower)
            ? lower.charAt(0).toUpperCase() + lower.slice(1)
            : cultureExpected(lower);
          if (!expected && cls === "unknown") {
            if (this.commonNamesByLower.has(lower)) {
              expected = this.commonNamesByLower.get(lower);
            } else if (this._dictHas(lower.charAt(0).toUpperCase() + lower.slice(1), dicts)) {
              expected = lower.charAt(0).toUpperCase() + lower.slice(1);
            }
          }
          if (!expected && cls === "misspelled" && lower.length >= 3
            && this._dictHas(lower.toUpperCase(), dicts)) {
            expected = lower.toUpperCase();
          }
        }
        if (expected) {
          issues.push({ kind: "culture", value: m[1], start: m.index, end: m.index + m[1].length, classification: "culture", expected: expected });
        } else if (cls !== "ok" && rules[cls]) {
          issues.push({ kind: "word", value: m[1], start: m.index, end: m.index + m[1].length, classification: cls });
        } else if (starts && (starts.has(m.index) || m[1] === "i") && cls === "ok") {
          issues.push({ kind: "capitalization", value: m[1], start: m.index, end: m.index + m[1].length, classification: "capitalization" });
        }
      } else if (rules.doublespace) {
        var run = classifySpaceRun(text, m.index, m[2].length);
        if (run) {
          issues.push({ kind: "doublespace", value: m[2], start: m.index, end: m.index + m[2].length, collapseTo: run.collapseTo });
        }
      }
    }

    var includeFixes = !(opts && opts.includeFixes === false);
    var typingSpan = (opts && typeof opts.caret === "number") ? wordAtCaret(text, opts.caret) : null;
    if (rules.misspelled && includeFixes) {
      this.attachRegionFixes(text, words, issues, dicts, typingSpan);
      this.attachViterbiFixes(text, words, issues, dicts, typingSpan);
    }
    var phraseCovered = rules.echo
      ? this.addPhraseRepetitionIssues(text, words, excludedList, issues, params.echoWindowWords)
      : new Set();
    if (rules.echo || rules.obscureRepeat) {
      this.addRepetitionIssues(words, rules, issues, phraseCovered, params);
    }
    if (rules.terminalPunctuation) {
      var trimmed = text.replace(/\s+$/, "");
      if (trimmed.length && !TERMINAL_PUNCT_RE.test(trimmed)
        && !excluded(trimmed.length - 1, trimmed.length)) {
        issues.push({ kind: "punctuation", value: trimmed.slice(-1), start: trimmed.length - 1, end: trimmed.length, classification: "punctuation" });
      }
    }
    if (rules.caps) {
      var flaggedRanges = issues
        .map(function (it) { return [it.start, it.end]; })
        .sort(function (a, b) { return a[0] - b[0] || a[1] - b[1]; });
      var flaggedCursor = rangeCursor(flaggedRanges);
      this._capsDeparturesFrom(text, capsObs).forEach(function (c) {
        if (!flaggedCursor(c.start, c.end)) issues.push(c);
      });
    }
    for (var stOut = 0; stOut < styleIssues.length; stOut++) {
      issues.push(styleIssues[stOut]);
    }
    if (styleIssues.length) {
      issues.sort(function (a, b) { return a.start - b.start || a.end - b.end; });
    }
    if (opts && typeof opts.caret === "number") {
      issues = hideTypingWord(issues, text, opts.caret);
    }
    return issues;
  };

  // ---------- single-word, backward, and bulk fix entry points ----------

  Checker.prototype.nearestMisspellingBehind = function (text, caret, opts) {
    var issues = this.analyze(text, opts);
    var best = null;
    for (var i = 0; i < issues.length; i++) {
      var issue = issues[i];
      if (issue.kind !== "word" || issue.classification !== "misspelled") continue;
      if (issue.start > caret) continue;
      if (!best || issue.start > best.start) best = issue;
    }
    return best;
  };

  // Stop at the nearest misspelling behind the caret; if it is ambiguous,
  // leave it alone rather than jumping to an unrelated older word out of view.
  Checker.prototype.applyNearestBackwardFix = function (textarea, opts) {
    if (textarea.readOnly || textarea.disabled
      || textarea.selectionStart !== textarea.selectionEnd) return { applied: false };
    var analyzeOpts = Object.assign({}, opts || {});
    delete analyzeOpts.caret;
    var caret = textarea.selectionStart;
    var text = textarea.value;
    if (rangeCursor(this.excludedRanges(text, analyzeOpts))(caret)) return { applied: false };
    var dicts = this.spellDictsFor(analyzeOpts);
    var issue = this.nearestMisspellingBehind(text, caret, analyzeOpts);
    if (!issue) return { applied: false };
    var span = null;
    if (issue.regionFix) {
      if (issue.regionFix.automatic) span = issue.regionFix;
    } else if (issue.contextFix && issue.contextFix.automatic) {
      span = issue.contextFix;
    } else {
      var correction = this._pickCorrection(issue.value, dicts);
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

  // Plans all safe fixes from one analysis pass so exclusions, ignored words,
  // and per-checker settings match highlights identically.
  Checker.prototype.localFix = function (text, opts) {
    var analyzeOpts = Object.assign({}, opts || {});
    delete analyzeOpts.caret;
    var checkers = this.resolveCheckers(analyzeOpts);
    var rules = rulesFromCheckers(checkers);
    var dicts = this.spellDictsOf(checkers);
    var issues = this.analyze(text, analyzeOpts);
    var excludedList = this.excludedRanges(text, analyzeOpts);
    var starts = rules.sentenceCapitalization
      ? this._strictSentenceStarts(text, this._capsObservationsWithRanges(text, excludedList, dicts), excludedList)
      : new Set();
    var edits = [];
    var wordChanges = [];
    var spaceRuns = 0;

    issues.forEach(function (issue) {
      var edit = null;
      if (issue.kind === "word" && issue.classification === "misspelled") {
        if (issue.regionFix) {
          if (issue.regionFix.automatic) edit = issue.regionFix;
        } else if (issue.contextFix && issue.contextFix.automatic) {
          edit = issue.contextFix;
        } else {
          var correction = this._pickCorrection(issue.value, dicts);
          if (correction) edit = { start: issue.start, end: issue.end, to: correction };
        }
      } else if (issue.kind === "capitalization") {
        edit = { start: issue.start, end: issue.end, to: issue.value.charAt(0).toUpperCase() + issue.value.slice(1) };
      } else if (issue.kind === "doublespace") {
        edit = { start: issue.start, end: issue.end, to: issue.collapseTo, spacing: true };
      } else if (issue.kind === "style_preference" && issue.automatic && issue.expected) {
        edit = { start: issue.start, end: issue.end, to: issue.expected };
      }
      if (edit && starts.has(edit.start) && !edit.spacing) {
        edit = Object.assign({}, edit, { to: edit.to.charAt(0).toUpperCase() + edit.to.slice(1) });
      }
      if (edit) edits.push(edit);
    }, this);

    var plan = planEdits(text, edits);
    plan.edits.forEach(function (edit) {
      if (edit.spacing) spaceRuns++;
      else wordChanges.push({ from: text.slice(edit.start, edit.end), to: edit.to, offset: edit.start });
    });
    return { text: plan.text, wordChanges: wordChanges, spaceRuns: spaceRuns, edits: plan.edits };
  };

  Checker.prototype.applyFixes = function (textarea, opts) {
    var fix = this.localFix(textarea.value, opts);
    fix.applied = applyEdits(textarea, fix.edits);
    return fix;
  };

  // Re-analyzes at click time and replaces complete, still-active issue spans.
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
