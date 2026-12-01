#!/usr/bin/env node
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import process from 'node:process'

const LIMITS = {
  'apps/desktop/src-tauri/src/service/workflow/process.rs': 400,
  'apps/desktop/src-tauri/src/service/plugin/internal/mod.rs': 400,
}

let failed = false
for (const [file, limit] of Object.entries(LIMITS)) {
  const path = resolve(file)
  let lines
  try {
    lines = readFileSync(path, 'utf8').split('\n').length
  }
  catch {
    console.log(`FILE_SPLIT_GUARD: ${file} missing - FAIL`)
    failed = true
    continue
  }
  const ok = lines <= limit
  if (!ok)
    failed = true
  console.log(`FILE_SPLIT_GUARD: ${file} ${lines} lines (limit ${limit}) ${ok ? 'OK' : 'FAIL'}`)
}
console.log(failed ? 'FILE_SPLIT_GUARD: FAIL' : 'FILE_SPLIT_GUARD: PASS')
process.exit(failed ? 1 : 0)
