// Usage: node netlog.mjs <port> <seconds>  - logs the page's network requests
const [port, secs] = process.argv.slice(2)
let pages = []
for (let i = 0; i < 40 && !pages.length; i++) {
  try { pages = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).filter(p => p.type === 'page') } catch {}
  if (!pages.length) await new Promise(r => setTimeout(r, 250))
}
const page = pages[0]
const ws = new WebSocket(page.webSocketDebuggerUrl)
await new Promise(r => ws.addEventListener('open', r))
const t0 = Date.now()
const reqs = new Map()
ws.addEventListener('message', (m) => {
  const msg = JSON.parse(m.data)
  const t = ((Date.now() - t0) / 1000).toFixed(2)
  if (msg.method === 'Network.requestWillBeSent') {
    const u = msg.params.request.url
    if (u.includes('/proxy/')) { reqs.set(msg.params.requestId, u); console.log(`${t}s SEND ${msg.params.request.method} ${u.replace(/^.*\/proxy\//, '').slice(0, 90)}`) }
  } else if (msg.method === 'Network.responseReceived' && reqs.has(msg.params.requestId)) {
    console.log(`${t}s RESP ${msg.params.response.status} ${reqs.get(msg.params.requestId).replace(/^.*\/proxy\//, '').slice(0, 60)}`)
  } else if (msg.method === 'Network.loadingFailed' && reqs.has(msg.params.requestId)) {
    console.log(`${t}s FAIL ${msg.params.errorText} ${reqs.get(msg.params.requestId).replace(/^.*\/proxy\//, '').slice(0, 60)}`)
  } else if (msg.method === 'Runtime.consoleAPICalled') {
    console.log(`${t}s CONSOLE ${msg.params.type} ${msg.params.args.map(a => a.value ?? a.description).join(' ').slice(0, 160)}`)
  } else if (msg.method === 'Runtime.exceptionThrown') {
    console.log(`${t}s EXCEPTION ${(msg.params.exceptionDetails.exception?.description ?? msg.params.exceptionDetails.text).slice(0, 200)}`)
  }
})
ws.send(JSON.stringify({ id: 1, method: 'Network.enable' }))
ws.send(JSON.stringify({ id: 2, method: 'Runtime.enable' }))
console.log(`watching ${page.url}`)
await new Promise(r => setTimeout(r, Number(secs) * 1000))
ws.close()
