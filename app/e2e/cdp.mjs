// Small client that talks to WebView2 over the Chrome DevTools Protocol (Node 22, no dependencies).
export async function connect(port = 9333, known = []) {
  let page;
  for (let i = 0; i < 100 && !page; i++) {
    try {
      const pages = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
      page = pages.find((p) => p.type === "page" && !known.includes(p.id));
    } catch {}
    if (!page) await new Promise((r) => setTimeout(r, 100));
  }
  if (!page) throw new Error("the WebView2 debugging port did not open");
  const socket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((ok, no) => ((socket.onopen = ok), (socket.onerror = no)));
  let id = 0;
  const waiting = new Map();
  const listeners = new Map();
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data);
    if (message.id) {
      const { ok, no } = waiting.get(message.id);
      waiting.delete(message.id);
      message.error ? no(new Error(message.error.message)) : ok(message.result);
    } else listeners.get(message.method)?.(message.params);
  };
  const send = (method, params = {}) =>
    new Promise((ok, no) => {
      waiting.set(++id, { ok, no });
      socket.send(JSON.stringify({ id, method, params }));
    });
  const evaluate = async (expression) => {
    const { result, exceptionDetails } = await send("Runtime.evaluate", {
      expression, awaitPromise: true, returnByValue: true,
    });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  };
  return { id: page.id, send, evaluate, on: (name, fn) => listeners.set(name, fn), close: () => socket.close() };
}
