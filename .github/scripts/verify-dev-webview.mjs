#!/usr/bin/env node
import { Buffer } from 'node:buffer'
import fs from 'node:fs'
import http from 'node:http'
import process from 'node:process'

const USAGE = 'Usage: DSH_CDP_PORT=9333 DSH_CDP_HOST_PATTERN=localhost:1420 DSH_CDP_GUEST_PATTERN=127.0.0.1:3081 node .github/scripts/verify-dev-webview.mjs\nRequires a running dev desktop with --remote-debugging-port=<PORT>.\nOptional: DSH_CDP_TIMEOUT_MS=90000 DSH_CDP_SCREENSHOT=/path/shot.png'

if (process.argv.includes('--help')) {
  console.log(USAGE)
  process.exit(0)
}

const PORT = Number(process.env.DSH_CDP_PORT || 9333)
const HOST_PATTERN = process.env.DSH_CDP_HOST_PATTERN || 'localhost:1420'
const GUEST_PATTERN = process.env.DSH_CDP_GUEST_PATTERN || '127.0.0.1:3081'
const TIMEOUT_MS = Number(process.env.DSH_CDP_TIMEOUT_MS || 90000)
const SHOT = process.env.DSH_CDP_SCREENSHOT || ''

function fail(msg) {
  console.error(`WEBVIEW_REGRESSION=FAIL ${msg}`)
  process.exit(1)
}

function getJson(url) {
  return new Promise((resolve, reject) => {
    const req = http.get(url, (res) => {
      let data = ''
      res.on('data', (chunk) => {
        data += chunk
      })
      res.on('end', () => {
        try {
          resolve(JSON.parse(data))
        }
        catch (error) {
          reject(error)
        }
      })
    })
    req.on('error', reject)
    req.setTimeout(5000, () => {
      req.destroy(new Error('CDP list timeout'))
    })
  })
}

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))

async function connect(wsUrl) {
  const ws = new WebSocket(wsUrl)
  await new Promise((resolve, reject) => {
    ws.onopen = resolve
    ws.onerror = reject
  })
  let id = 0
  const pending = new Map()
  ws.onmessage = (event) => {
    const message = JSON.parse(event.data)
    if (message.id && pending.has(message.id)) {
      pending.get(message.id)(message)
      pending.delete(message.id)
    }
  }
  const send = (method, params = {}) => new Promise((resolve) => {
    const mid = ++id
    pending.set(mid, resolve)
    ws.send(JSON.stringify({ id: mid, method, params }))
  })
  return { ws, send }
}

async function evalJs(conn, expression, awaitPromise = false) {
  const reply = await conn.send('Runtime.evaluate', { expression, awaitPromise, returnByValue: true })
  return reply.result && reply.result.result ? reply.result.result.value : undefined
}

const targetDeadline = Date.now() + TIMEOUT_MS
let host = null
let guest = null
while (Date.now() < targetDeadline) {
  let targets = []
  try {
    targets = await getJson(`http://127.0.0.1:${PORT}/json/list`)
  }
  catch (error) {
    fail(`cannot reach CDP on port ${PORT}: ${error.message}`)
  }
  host = targets.find(t => t.type === 'page' && t.url.includes(HOST_PATTERN)) || host
  guest = targets.find(t => t.type === 'webview' && t.url.includes(GUEST_PATTERN)) || guest
  if (host && guest)
    break
  await sleep(2000)
}
if (!host)
  fail(`host target not found (pattern ${HOST_PATTERN})`)
if (!guest)
  fail(`guest webview target not found (pattern ${GUEST_PATTERN})`)

const h = await connect(host.webSocketDebuggerUrl)
let about
try {
  about = await evalJs(h, '(async()=>{try{const r=await window.__TAURI_INTERNALS__.invoke(\'get_desktop_about\');return {ok:true,version:r.version,repo:r.repo}}catch(e){return {ok:false,error:String(e)}}})()', true)
}
catch (error) {
  fail(`about invoke threw: ${error.message}`)
}
h.ws.close()
console.log(`ABOUT=${JSON.stringify(about)}`)
if (!about || about.ok !== true)
  fail('get_desktop_about did not resolve')
if (!about.version || about.version === '-')
  fail('about version missing')
if (!about.repo || !String(about.repo).includes('github.com'))
  fail('about repo missing')

const g = await connect(guest.webSocketDebuggerUrl)
let info = null
const deadline = Date.now() + TIMEOUT_MS
while (Date.now() < deadline) {
  info = await evalJs(g, '(function(){const root=document.querySelector(\'#root\');return {ready:document.readyState,bodyLen:document.body?document.body.innerText.length:0,rootKids:root?root.children.length:0,hasBoot:!!window.__DSH_BOOT__}})()')
  if (info && info.bodyLen > 50 && info.rootKids > 0 && info.hasBoot)
    break
  await sleep(2000)
}
g.ws.close()
console.log(`GUEST=${JSON.stringify(info)}`)
if (!info || info.bodyLen <= 50 || info.rootKids <= 0 || !info.hasBoot)
  fail('guest webview did not render harness')

if (SHOT) {
  const g2 = await connect(guest.webSocketDebuggerUrl)
  const shot = await g2.send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: false })
  g2.ws.close()
  if (shot.result && shot.result.data) {
    fs.writeFileSync(SHOT, Buffer.from(shot.result.data, 'base64'))
    console.log(`SCREENSHOT=${SHOT}`)
  }
  else {
    console.error('SCREENSHOT_UNAVAILABLE')
  }
}
console.log(`WEBVIEW_REGRESSION=PASS version=${about.version} repo=${about.repo}`)
process.exit(0)
