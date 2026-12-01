import { existsSync, readFileSync } from 'node:fs'
import path from 'node:path'
import process from 'node:process'
import { fileURLToPath } from 'node:url'

const NL = String.fromCharCode(10)
const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..')

const SPECS = [
  { source: 'apps/desktop/src-tauri/src/service/workflow/process.rs', tests: 'apps/desktop/src-tauri/src/service/workflow/process/tests.rs', minimum: 47 },
  { source: 'apps/desktop/src-tauri/src/service/plugin/internal/mod.rs', tests: 'apps/desktop/src-tauri/src/service/plugin/internal/tests.rs', minimum: 28 },
  { source: 'apps/desktop/src-tauri/src/service/cli/shim/build.rs', tests: 'apps/desktop/src-tauri/src/service/cli/shim/build/tests.rs', minimum: 42 },
]

function countTests(text) {
  let count = 0
  for (const marker of ['#[test]', '#[tokio::test]']) {
    let at = text.indexOf(marker)
    while (at !== -1) {
      count += 1
      at = text.indexOf(marker, at + marker.length)
    }
  }
  return count
}

function hasModTests(sourceText) {
  for (const line of sourceText.split(NL)) {
    if (line.trim() === 'mod tests;')
      return true
  }
  return false
}

function checkSpec(spec, root, overrides) {
  const opts = overrides || {}
  const sourcePath = path.join(root, spec.source)
  const testsPath = path.join(root, spec.tests)
  const sourceText = opts.sourceText !== undefined ? opts.sourceText : (existsSync(sourcePath) ? readFileSync(sourcePath, 'utf8') : null)
  const testsText = opts.testsText !== undefined ? opts.testsText : (existsSync(testsPath) ? readFileSync(testsPath, 'utf8') : null)
  if (sourceText === null)
    return { ok: false, reason: `missing source: ${spec.source}` }
  if (testsText === null)
    return { ok: false, reason: `missing tests: ${spec.tests}` }
  if (!hasModTests(sourceText))
    return { ok: false, reason: `no mod tests; declaration in ${spec.source}` }
  const count = countTests(testsText)
  if (count < spec.minimum)
    return { ok: false, reason: `${spec.tests}: ${count} tests < baseline ${spec.minimum}` }
  return { ok: true, reason: `${spec.tests}: ${count} tests >= ${spec.minimum}` }
}

function checkAll(root) {
  const results = SPECS.map(spec => Object.assign({ spec }, checkSpec(spec, root)))
  return { ok: results.every(result => result.ok), results }
}

function selfTest() {
  const decl = `#[cfg(test)]${NL}mod tests;${NL}`
  const noDecl = `// nothing here${NL}`
  const tests = n => `#[test]${NL}fn t() {}${NL}`.repeat(n)
  const cases = [
    ['positive 47/28/42 declarations', checkSpec(SPECS[0], ROOT, { sourceText: decl, testsText: tests(47) }).ok && checkSpec(SPECS[1], ROOT, { sourceText: decl, testsText: tests(28) }).ok && checkSpec(SPECS[2], ROOT, { sourceText: decl, testsText: tests(42) }).ok],
    ['tokio test counted', countTests(`#[tokio::test]${NL}async fn t() {}`) === 1],
    ['missing declaration', !checkSpec(SPECS[0], ROOT, { sourceText: noDecl, testsText: tests(47) }).ok],
    ['missing source file', !checkSpec(SPECS[0], ROOT, { sourceText: null, testsText: tests(47) }).ok],
    ['missing tests file', !checkSpec(SPECS[0], ROOT, { sourceText: decl, testsText: null }).ok],
    ['below baseline', !checkSpec(SPECS[0], ROOT, { sourceText: decl, testsText: tests(46) }).ok],
    ['exact baseline', checkSpec(SPECS[0], ROOT, { sourceText: decl, testsText: tests(47) }).ok],
  ]
  for (const entry of cases) {
    console.log(`${entry[1] ? 'PASS' : 'FAIL'} self-test: ${entry[0]}`)
  }
  const ok = cases.every(entry => entry[1])
  console.log(`TEST_SPLIT_SELFTEST=${ok ? 'PASS' : 'FAIL'}`)
  process.exit(ok ? 0 : 1)
}

if (process.argv.includes('--self-test')) {
  selfTest()
}

const result = checkAll(ROOT)
for (const item of result.results) {
  console.log(`${item.ok ? 'PASS' : 'FAIL'} ${item.reason}`)
}
console.log(`TEST_SPLIT_GATE=${result.ok ? 'PASS' : 'FAIL'}`)
process.exit(result.ok ? 0 : 1)
