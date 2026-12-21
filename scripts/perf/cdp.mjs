// Evaluates a JavaScript expression in a WebView2 page through the Chrome
// DevTools Protocol. Used only by the memory benchmark.
// Usage: node cdp.mjs <port> <popup|settings> <expression>
const [, , port, which, expression] = process.argv;

const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
const pages = list.filter((t) => t.type === 'page');
const target = pages.find((t) =>
  which === 'settings' ? t.url.includes('#settings') : !t.url.includes('#settings'),
);
if (!target) {
  console.error(`no ${which} page among: ${pages.map((p) => p.url).join(', ')}`);
  process.exit(1);
}

const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  ws.onopen = resolve;
  ws.onerror = reject;
});
ws.send(
  JSON.stringify({
    id: 1,
    method: 'Runtime.evaluate',
    params: { expression, awaitPromise: true, returnByValue: true },
  }),
);
const reply = await new Promise((resolve) => {
  ws.onmessage = (m) => {
    const msg = JSON.parse(m.data);
    if (msg.id === 1) resolve(msg);
  };
});
ws.close();
console.log(JSON.stringify(reply.result ?? reply.error));
process.exit(reply.error || reply.result?.exceptionDetails ? 1 : 0);
