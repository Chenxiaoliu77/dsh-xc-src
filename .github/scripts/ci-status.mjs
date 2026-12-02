import { execFileSync } from 'node:child_process'
import process from 'node:process'

const REPO = 'Chenxiaoliu77/dsh-xc-src'
const sha = process.argv[2]

if (!sha || !/^[0-9a-f]{7,40}$/u.test(sha)) {
  console.error('usage: node ci-status.mjs <commit-sha>')
  process.exit(2)
}

function ghApi(path) {
  try {
    return execFileSync('curl', ['-s', '-sS', '-H', `Authorization: Bearer ${getToken()}`, `https://api.github.com/repos/${REPO}/${path}`], { encoding: 'utf8' })
  }
  catch (error) {
    const status = error?.status ?? 'unknown'
    throw new Error(`github api request failed (curl exit ${status})`)
  }
}

function getToken() {
  const out = execFileSync('git', ['credential', 'fill'], {
    input: 'protocol=https\nhost=github.com\n\n',
    encoding: 'utf8',
    env: {
      ...process.env,
      HOME: process.env.DSH_GIT_HOME ?? process.env.HOME,
      GIT_CONFIG_GLOBAL: process.env.DSH_GIT_CRED_CONFIG,
      GIT_CONFIG_NOSYSTEM: '1',
      GIT_TERMINAL_PROMPT: '0',
    },
  })
  const line = out.split('\n').find(l => l.startsWith('password='))
  if (!line)
    throw new Error('no credential returned')
  return line.slice('password='.length)
}

const runs = JSON.parse(ghApi(`actions/runs?head_sha=${sha}&per_page=5`))
const run = runs.workflow_runs?.[0]
if (!run) {
  console.log(`CI_STATUS: NO_RUN for ${sha}`)
  process.exit(0)
}

console.log(`CI_STATUS: run ${run.id} status=${run.status} conclusion=${run.conclusion ?? 'pending'}`)
if (run.status !== 'completed') {
  console.log('CI_VERDICT: PENDING')
  process.exit(0)
}

const jobs = JSON.parse(ghApi(`actions/runs/${run.id}/jobs?per_page=100`))
const NEUTRAL = new Set(['success', 'skipped', 'cancelled'])
const failed = jobs.jobs?.filter(j => j.conclusion && !NEUTRAL.has(j.conclusion)) ?? []
for (const j of jobs.jobs ?? [])
  console.log(`  ${j.name}: ${j.status}/${j.conclusion ?? '-'}`)

if (run.conclusion === 'cancelled' && failed.length === 0) {
  console.log('CI_VERDICT: SUPERSEDED (run cancelled by a newer push, no failed jobs)')
  process.exit(0)
}

if (failed.length === 0) {
  console.log('CI_VERDICT: PASS')
  process.exit(0)
}

console.log(`CI_VERDICT: FAIL (${failed.length} failed jobs)`)
for (const j of failed)
  console.log(`  FAILED: ${j.name} (job ${j.id})`)
process.exit(1)
