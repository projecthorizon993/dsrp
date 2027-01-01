// Runs only in dsrp's newly-created ephemeral non-Linux authentication webview.
// Relays same-origin https://discord.com/api/v<n>/... requests (XHR and fetch)
// over IPC to Rust so the login token is born on dsrp's own wreq TLS connection
// and cookie jar—eliminating the WebView2 -> wreq token hand-over.
// Stand-in WebSocket captures QR-login IDENTIFY tokens without opening a competing gateway.
(() => {
  if (window !== window.top || location.origin !== "https://discord.com") return;
  const capability = "__SEREIN_LOGIN_CAPABILITY__";
  const prefix = capability + "R:";
  const opened = Date.now();
  let nextId = 1;
  let closed = false;
  const pending = new Map();

  const allowedApi = value => {
    try {
      const url = new URL(String(value), location.href);
      return url.origin === "https://discord.com" && /^\/api\/v\d+\//.test(url.pathname)
        ? url.href
        : null;
    } catch { return null; }
  };

  const isGateway = value => {
    try {
      const url = new URL(String(value), location.href);
      return url.protocol === "wss:" && (url.hostname === "gateway.discord.gg" || (url.hostname.startsWith("gateway-") && url.hostname.endsWith(".discord.gg")));
    } catch { return false; }
  };

  const postReq = (method, url, headers, body, onReply) => {
    if (closed || Date.now() - opened > 600000) {
      onReply({ status: 0, headers: [], body: "", held: true });
      return 0;
    }
    if (pending.size >= 24) {
      onReply({ status: 0, headers: [], body: "", held: false });
      return 0;
    }
    const id = nextId++;
    const timer = setTimeout(() => {
      if (pending.has(id)) {
        pending.delete(id);
        onReply({ status: 0, headers: [], body: "", held: false });
      }
    }, 90000);
    pending.set(id, { onReply, timer });
    try {
      const payload = JSON.stringify({ id, method, url, headers, body: typeof body === "string" ? body : null });
      window.ipc.postMessage(prefix + payload);
    } catch {
      clearTimeout(timer);
      pending.delete(id);
      onReply({ status: 0, headers: [], body: "", held: false });
      return 0;
    }
    return id;
  };

  Object.defineProperty(window, "__serein_relay_reply", {
    value: reply => {
      if (!reply || typeof reply.id !== "number") return;
      const entry = pending.get(reply.id);
      if (!entry) return;
      clearTimeout(entry.timer);
      pending.delete(reply.id);
      entry.onReply(reply);
    },
    configurable: false,
    writable: false,
  });

  // Patch XMLHttpRequest for same-origin /api/v<n>/... requests.
  const OrigXHR = window.XMLHttpRequest;
  const meta = new WeakMap();
  const origOpen = OrigXHR.prototype.open;
  const origSetHeader = OrigXHR.prototype.setRequestHeader;
  const origSend = OrigXHR.prototype.send;
  const origAbort = OrigXHR.prototype.abort;
  const origGetHeader = OrigXHR.prototype.getResponseHeader;
  const origGetAllHeaders = OrigXHR.prototype.getAllResponseHeaders;

  OrigXHR.prototype.open = function(method, url, asyncFlag, user, password) {
    const target = allowedApi(url);
    if (target && asyncFlag !== false) {
      meta.set(this, { method: String(method || "GET").toUpperCase(), url: target, headers: [], id: 0, reply: null, aborted: false });
      return;
    }
    meta.delete(this);
    return origOpen.call(this, method, url, asyncFlag === undefined ? true : asyncFlag, user, password);
  };

  OrigXHR.prototype.setRequestHeader = function(name, value) {
    const m = meta.get(this);
    if (m) {
      m.headers.push([String(name), String(value)]);
      return;
    }
    return origSetHeader.call(this, name, value);
  };

  OrigXHR.prototype.getResponseHeader = function(name) {
    const m = meta.get(this);
    if (m && m.reply) {
      const lower = String(name).toLowerCase();
      const found = (m.reply.headers || []).find(([k]) => k.toLowerCase() === lower);
      return found ? found[1] : null;
    }
    return origGetHeader.call(this, name);
  };

  OrigXHR.prototype.getAllResponseHeaders = function() {
    const m = meta.get(this);
    if (m && m.reply) {
      return (m.reply.headers || []).map(([k, v]) => `${k}: ${v}`).join("\r\n");
    }
    return origGetAllHeaders.call(this);
  };

  OrigXHR.prototype.abort = function() {
    const m = meta.get(this);
    if (m) {
      m.aborted = true;
      if (m.id && pending.has(m.id)) {
        const entry = pending.get(m.id);
        clearTimeout(entry.timer);
        pending.delete(m.id);
      }
      return;
    }
    return origAbort.call(this);
  };

  const defineRO = (obj, prop, val) => {
    try { Object.defineProperty(obj, prop, { value: val, configurable: true }); } catch {}
  };

  OrigXHR.prototype.send = function(body) {
    const m = meta.get(this);
    if (!m) return origSend.call(this, body);
    const self = this;
    const bodyStr = body == null ? null : (typeof body === "string" ? body : null);
    m.id = postReq(m.method, m.url, m.headers, bodyStr, reply => {
      if (m.aborted || reply.held) return;
      m.reply = reply;
      defineRO(self, "readyState", 4);
      defineRO(self, "status", reply.status || 0);
      defineRO(self, "statusText", reply.status ? String(reply.status) : "");
      defineRO(self, "responseURL", m.url);
      let resp = reply.body || "";
      if (self.responseType === "json") {
        try { resp = JSON.parse(resp); } catch { resp = null; }
      }
      defineRO(self, "responseText", typeof reply.body === "string" ? reply.body : "");
      defineRO(self, "response", resp);
      if (typeof self.onreadystatechange === "function") try { self.onreadystatechange(new Event("readystatechange")); } catch {}
      try { self.dispatchEvent(new Event("readystatechange")); } catch {}
      if (reply.status > 0) {
        if (typeof self.onload === "function") try { self.onload(new Event("load")); } catch {}
        try { self.dispatchEvent(new Event("load")); } catch {}
      } else {
        if (typeof self.onerror === "function") try { self.onerror(new Event("error")); } catch {}
        try { self.dispatchEvent(new Event("error")); } catch {}
      }
      if (typeof self.onloadend === "function") try { self.onloadend(new Event("loadend")); } catch {}
      try { self.dispatchEvent(new Event("loadend")); } catch {}
    });
  };

  // Patch fetch for same-origin /api/v<n>/... requests.
  const origFetch = window.fetch;
  window.fetch = function(input, init) {
    const urlStr = input instanceof Request ? input.url : input;
    const target = allowedApi(urlStr);
    if (!target) return origFetch.apply(this, arguments);
    const method = String((init && init.method) || (input instanceof Request ? input.method : "GET")).toUpperCase();
    const h = new Headers((init && init.headers) || (input instanceof Request ? input.headers : undefined));
    const headers = [];
    h.forEach((v, k) => headers.push([k, v]));
    const body = init && typeof init.body === "string" ? init.body : null;
    return new Promise((resolve, reject) => {
      postReq(method, target, headers, body, reply => {
        if (reply.held) return;
        if (!reply.status) {
          reject(new TypeError("Network request failed"));
          return;
        }
        const rh = new Headers();
        for (const [k, v] of reply.headers || []) {
          try { rh.append(k, v); } catch {}
        }
        const noBody = reply.status === 204 || reply.status === 304 || reply.status === 205;
        resolve(new Response(noBody ? null : (reply.body || ""), { status: reply.status, headers: rh }));
      });
    });
  };

  // Stand-in WebSocket for Discord's gateway so QR-login IDENTIFY hands the token
  // to Rust without opening a competing gateway connection from WebView2.
  const OrigWS = window.WebSocket;
  window.WebSocket = function(url, protocols) {
    if (!isGateway(url)) return protocols !== undefined ? new OrigWS(url, protocols) : new OrigWS(url);
    const stub = {
      url: String(url),
      readyState: 0,
      CONNECTING: 0, OPEN: 1, CLOSING: 2, CLOSED: 3,
      binaryType: "blob",
      onopen: null, onmessage: null, onerror: null, onclose: null,
      addEventListener() {}, removeEventListener() {}, dispatchEvent() { return true; },
      send(data) {
        try {
          if (typeof data === "string") {
            const msg = JSON.parse(data);
            const tok = msg && msg.op === 2 && msg.d && typeof msg.d.token === "string" ? msg.d.token : null;
            if (tok && tok.length >= 16 && tok.length <= 2048 && !/\s/.test(tok) && !closed) {
              closed = true;
              window.ipc.postMessage(capability + tok);
            }
          }
        } catch {}
      },
      close() { stub.readyState = 3; },
    };
    setTimeout(() => {
      stub.readyState = 1;
      if (typeof stub.onopen === "function") try { stub.onopen(new Event("open")); } catch {}
      setTimeout(() => {
        if (typeof stub.onmessage === "function") {
          try { stub.onmessage(new MessageEvent("message", { data: JSON.stringify({ op: 10, d: { heartbeat_interval: 41250 } }) })); } catch {}
        }
      }, 10);
    }, 10);
    return stub;
  };
  window.WebSocket.prototype = OrigWS.prototype;
})();
