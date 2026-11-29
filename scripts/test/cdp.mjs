// Usage: node cdp.mjs <port> "<js expression>"
const [port, expr] = process.argv.slice(2)
const pages = await (await fetch(`http://127.0.0.1:${port}/json`)).json()
for (const page of pages.filter(p => p.type === 'page')) {
  console.log('PAGE', page.url)
  const ws = new WebSocket(page.webSocketDebuggerUrl)
  let id = 0
  const send = (method, params = {}) => ws.send(JSON.stringify({ id: ++id, method, params }))
  await new Promise(r => ws.addEventListener('open', r))
  ws.addEventListener('message', (m) => {
    const msg = JSON.parse(m.data)
    if (msg.method === 'Runtime.consoleAPICalled') console.log('CONSOLE', msg.params.type, msg.params.args.map(a => a.value ?? a.description).join(' '))
    if (msg.method === 'Runtime.exceptionThrown') console.log('EXCEPTION', msg.params.exceptionDetails.exception?.description ?? msg.params.exceptionDetails.text)
    if (msg.method === 'Log.entryAdded') console.log('LOG', msg.params.entry.level, msg.params.entry.text, msg.params.entry.url ?? '')
    if (msg.id === 3) console.log('EVAL', JSON.stringify(msg.result?.result?.value ?? msg.result))
  })
  send('Runtime.enable'); send('Log.enable')
  send('Runtime.evaluate', { expression: expr, returnByValue: true, awaitPromise: true })
  await new Promise(r => setTimeout(r, 1500))
  ws.close()
}
