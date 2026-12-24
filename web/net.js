  // two players: lines to and from the other side, through tools/host.py (src/versus.rs)
  var net = { inbox: [], outbox: [], source: null, token: "", busy: false };
  function netFlush() {
    if (net.busy || !net.token || !net.outbox.length) return;
    var lines = [], size = 0;
    while (net.outbox.length && size < 500000) { size += net.outbox[0].length + 1; lines.push(net.outbox.shift()); }
    var x = new XMLHttpRequest();
    x.open("POST", "send?token=" + net.token);
    net.busy = true;
    x.onloadend = function () { net.busy = false; if (x.status !== 204 && net.source) net.inbox.push("gone"); netFlush(); };
    x.send(lines.join("\n"));
  }
  function netClose() {
    if (net.source) net.source.close();
    net.source = null; net.token = ""; net.inbox = []; net.outbox = [];
  }
  miniquad_add_plugin({ name: "net", version: 0, register_plugin: function (imports) {
    imports.env.net_open = function () {
      var code = location.hash.slice(1);
      if (!/^https?:$/.test(location.protocol) || !/^\d{6}$/.test(code)) return 0;
      netClose();
      net.source = new EventSource("events?code=" + code);
      net.source.onmessage = function (e) {
        var words = e.data.split(" ");
        if (words[0] === "seat") { net.token = words[2]; net.inbox.push("seat " + words[1]); netFlush(); return; }
        net.inbox.push(e.data);
        if (e.data === "full") net.source.close();
      };
      net.source.onerror = function () { net.source.close(); net.inbox.push("gone"); };
      return 1;
    };
    imports.env.net_close = function () {
      netClose();
    };
    imports.env.net_send = function (ptr, len) {
      var text = new TextDecoder().decode(new Uint8Array(wasm_memory.buffer, ptr, len));
      Array.prototype.push.apply(net.outbox, text.split("\n"));
      netFlush();
    };
    imports.env.net_recv = function (ptr, cap) {
      if (!net.inbox.length) return 0;
      var bytes = new TextEncoder().encode(net.inbox.shift()).subarray(0, cap);
      new Uint8Array(wasm_memory.buffer, ptr, bytes.length).set(bytes);
      return bytes.length;
    };
  } });
