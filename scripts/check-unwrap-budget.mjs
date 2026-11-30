import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import process from 'node:process'
import { pathToFileURL } from 'node:url'

const ROOT = process.env.GITHUB_WORKSPACE || process.cwd()
const SRC = path.join(ROOT, 'apps/desktop/src-tauri/src')
const BUDGET = path.join(ROOT, 'scripts/unwrap-budget.json')

export function walk(dir) {
  const out = []
  for (const name of readdirSync(dir)) {
    const p = path.join(dir, name)
    if (statSync(p).isDirectory()) {
      out.push(...walk(p))
    }
    else if (name.endsWith('.rs') && !/_tests\.rs$/.test(name) && name !== 'tests.rs') {
      out.push(p)
    }
  }
  return out
}

export function maskSource(text) {
  const out = text.split('')
  const n = text.length
  const blank = (from, to) => {
    for (let k = from; k < to && k < n; k++) {
      if (out[k] !== '\n' && out[k] !== '\r') {
        out[k] = ' '
      }
    }
  }
  let i = 0
  while (i < n) {
    const c = text[i]
    const c2 = text[i + 1]
    if (c === '/' && c2 === '/') {
      let j = i + 2
      while (j < n && text[j] !== '\n') {
        j++
      }
      blank(i, j)
      i = j
      continue
    }
    if (c === '/' && c2 === '*') {
      let j = i + 2
      let depth = 1
      while (j < n && depth > 0) {
        if (text[j] === '/' && text[j + 1] === '*') {
          depth++
          j += 2
        }
        else if (text[j] === '*' && text[j + 1] === '/') {
          depth--
          j += 2
        }
        else {
          j++
        }
      }
      blank(i, j)
      i = j
      continue
    }
    let hash = -1
    if (c === 'r' || (c === 'b' && c2 === 'r')) {
      let p = c === 'b' ? i + 1 : i
      if (text[p] === 'r') {
        p++
        let h = 0
        while (text[p] === '#') {
          h++
          p++
        }
        if (text[p] === '"') {
          hash = h
        }
      }
    }
    if (hash >= 0) {
      const close = `"${'#'.repeat(hash)}`
      let j = text.indexOf(close, i + (c === 'b' ? 1 : 0) + 1 + hash + 1)
      j = j < 0 ? n : j + close.length
      blank(i, j)
      i = j
      continue
    }
    if (c === '"' || (c === 'b' && c2 === '"')) {
      let j = c === 'b' ? i + 2 : i + 1
      while (j < n) {
        if (text[j] === '\\') {
          j += 2
          continue
        }
        if (text[j] === '"') {
          j++
          break
        }
        j++
      }
      blank(i, j)
      i = j
      continue
    }
    if (c === '\'') {
      let j = i + 1
      let ok = false
      while (j < n && j < i + 6) {
        if (text[j] === '\\') {
          j += 2
          continue
        }
        if (text[j] === '\'') {
          ok = true
          j++
          break
        }
        if (text[j] === '\n') {
          break
        }
        j++
      }
      if (ok) {
        blank(i, j)
        i = j
        continue
      }
    }
    i++
  }
  return out.join('')
}

export function testRanges(masked) {
  const ranges = []
  const re = /#[ \t]*\[[ \t]*(?:cfg[ \t]*\([ \t]*(?:test\b|all\([^)]*\btest\b[^)]*\))[^)]*\)|(?:tokio::)?test(?:[ \t]*\([^\]]*\))?)[ \t]*\]/g
  let m = re.exec(masked)
  while (m) {
    let p = re.lastIndex
    let guard = 0
    while (guard++ < 100) {
      while (p < masked.length && /\s/.test(masked[p])) {
        p++
      }
      if (masked[p] === '#') {
        const end = masked.indexOf(']', p)
        if (end < 0) {
          break
        }
        p = end + 1
        continue
      }
      break
    }
    const rest = masked.slice(p)
    let open = -1
    let stop = -1
    if (/^(?:pub\s+)?(?:async\s+)?(?:unsafe\s+)?fn\s/.test(rest)) {
      const paren = masked.indexOf(')', p)
      open = masked.indexOf('{', paren < 0 ? p : paren)
    }
    else if (/^mod\s+\w+\s*\{/.test(rest)) {
      open = masked.indexOf('{', p)
    }
    if (open >= 0) {
      let depth = 0
      let j = open
      for (; j < masked.length; j++) {
        if (masked[j] === '{') {
          depth++
        }
        else if (masked[j] === '}') {
          depth--
          if (depth === 0) {
            j++
            break
          }
        }
      }
      stop = j
    }
    else if (/^use\s/.test(rest) || /^mod\s+\w+\s*;/.test(rest)) {
      const semi = masked.indexOf(';', p)
      stop = semi < 0 ? p : semi + 1
    }
    if (stop > m.index) {
      ranges.push([m.index, stop])
    }
    m = re.exec(masked)
  }
  return ranges
}

export function countText(text) {
  const ranges = testRanges(maskSource(text))
  const inTest = pos => ranges.some(([a, b]) => pos >= a && pos < b)
  let total = 0
  let production = 0
  for (const re of [/\.unwrap\(\)/g, /\.expect\(/g]) {
    let m = re.exec(text)
    while (m) {
      total++
      if (!inTest(m.index)) {
        production++
      }
      m = re.exec(text)
    }
  }
  return { total, production }
}

function countFiles() {
  const perFile = {}
  const perFileProduction = {}
  let total = 0
  let production = 0
  for (const file of walk(SRC)) {
    const c = countText(readFileSync(file, 'utf8'))
    if (c.total === 0) {
      continue
    }
    const rel = path.relative(ROOT, file).split(path.sep).join('/')
    perFile[rel] = c.total
    perFileProduction[rel] = c.production
    total += c.total
    production += c.production
  }
  return { total, production, perFile, perFileProduction }
}

function selfTest() {
  const cases = [
    ['production', 'fn f(){ let _ = x.unwrap(); }', 1, 1],
    ['test module', '#[cfg(test)] mod tests { #[test] fn t(){ let _ = x.unwrap(); } }', 1, 0],
    ['test fn', '#[cfg(test)] fn t() { let _ = x.expect("}"); } fn g(){ let _ = y.unwrap(); }', 2, 1],
    ['nested comments', '/* } { */ #[cfg(test)] mod tests { fn t(){ x.unwrap(); } }', 1, 0],
    ['raw string', 'fn f(){ let s = r#"}"#; let _ = x.unwrap(); }', 1, 1],
    ['cfg(test,other) is test-gated', '#[cfg(test, unix)] fn t(){ x.unwrap(); } fn p(){ y.unwrap(); }', 2, 1],
    ['tokio::test fn', '#[tokio::test] async fn t(){ x.unwrap(); } fn p(){ y.unwrap(); }', 2, 1],
    ['mixed', '#[cfg(test)] mod tests { fn t(){ x.unwrap(); } } fn p(){ y.unwrap(); z.expect("e"); }', 3, 2],
  ]
  let bad = 0
  for (const [name, text, wantTotal, wantProd] of cases) {
    const got = countText(text)
    const ok = got.total === wantTotal && got.production === wantProd
    const line = `${(ok ? 'PASS ' : 'FAIL ') + name} total=${got.total}/${wantTotal} production=${got.production}/${wantProd}`
    console.log(line)
    if (!ok) {
      bad++
    }
  }
  if (bad) {
    throw new Error(`SELF_TEST: ${bad} fixture(s) failed`)
  }
}

function main() {
  if (process.argv[2] === '--self-test') {
    selfTest()
    return
  }
  const current = countFiles()
  if (process.argv[2] === 'baseline') {
    const payload = `${JSON.stringify({ total: current.total, production: current.production, perFile: current.perFile, perFileProduction: current.perFileProduction }, null, 2)}\n`
    writeFileSync(BUDGET, payload)
    console.log(`UNWRAP_BUDGET: baseline written total=${current.total} production=${current.production}`)
    return
  }
  let budget
  try {
    budget = JSON.parse(readFileSync(BUDGET, 'utf8'))
  }
  catch (error) {
    throw new Error(`UNWRAP_BUDGET: cannot read baseline: ${error.message}`)
  }
  const regressions = []
  for (const [file, n] of Object.entries(current.perFile)) {
    const before = budget.perFile[file] || 0
    if (n > before) {
      regressions.push(`${file}: ${before} -> ${n}`)
    }
  }
  const prodRegression = []
  for (const [file, n] of Object.entries(current.perFileProduction)) {
    const before = (budget.perFileProduction || {})[file] || 0
    if (n > before) {
      prodRegression.push(`${file}: ${before} -> ${n}`)
    }
  }
  if (regressions.length) {
    throw new Error(`UNWRAP_BUDGET: regression detected\n${regressions.join('\n')}`)
  }
  if (prodRegression.length) {
    throw new Error(`UNWRAP_BUDGET: production regression detected\n${prodRegression.join('\n')}`)
  }
  console.log(`UNWRAP_BUDGET: total=${current.total}/${budget.total} production=${current.production}/${budget.production} improved=${budget.total - current.total}`)
}

const entry = process.argv[1]
if (entry && import.meta.url === pathToFileURL(path.resolve(entry)).href) {
  try {
    main()
  }
  catch (error) {
    console.error(error.message)
    process.exitCode = 1
  }
}
