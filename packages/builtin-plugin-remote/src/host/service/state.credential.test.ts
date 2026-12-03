import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const statePath = vi.hoisted(() => ({ value: '' }))
const machineTable = vi.hoisted(() => ({ enabled: false, machines: new Map<string, unknown>() }))

vi.mock('dsh-tauri', () => ({ defineService: <T>(service: T): T => service }))
vi.mock('../config/runtime', () => ({
  machineTable,
  stateDocumentPath: () => statePath.value,
}))

import { MachineId } from '../types/index'
import { state } from './state'

let dir: string
beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), 'dsh-cred-e2e-'))
  statePath.value = join(dir, 'machines.json')
  machineTable.enabled = false
  machineTable.machines.clear()
})
afterEach(() => {
  rmSync(dir, { recursive: true, force: true })
})

describe('凭据落盘端到端加密（state.save → storage → driver）', () => {
  it('经公开 save 存带密码的机器：磁盘为密文且无明文，load 可还原', async () => {
    const password = 'super-secret-pw-9911'
    const passphrase = 'super-secret-pp-9911'
    await state.save({
      id: MachineId('m1'),
      name: 'm1',
      host: 'example.host',
      port: 22,
      user: 'u',
      password,
      passphrase,
      remotePort: 3089,
    })

    const raw = readFileSync(statePath.value, 'utf8')
    expect(raw.startsWith('enc:v1:')).toBe(true)
    expect(raw).not.toContain(password)
    expect(raw).not.toContain(passphrase)

    const loaded = await state.load()
    expect(loaded.machines['m1']?.password).toBe(password)
    expect(loaded.machines['m1']?.passphrase).toBe(passphrase)
  })

  it('历史明文 machines.json 经 load 可读，随后 save 自动加密回写', async () => {
    const legacy = JSON.stringify({
      version: 1,
      enabled: true,
      machines: {
        m2: { id: 'm2', name: 'm2', host: 'h', port: 22, user: 'u', remotePort: 3090, password: 'legacy-pw-42' },
      },
    })
    const { writeFileSync } = await import('node:fs')
    writeFileSync(statePath.value, legacy)

    const loaded = await state.load()
    expect(loaded.machines['m2']?.password).toBe('legacy-pw-42')

    await state.save({ ...loaded.machines['m2']! })
    const raw = readFileSync(statePath.value, 'utf8')
    expect(raw.startsWith('enc:v1:')).toBe(true)
    expect(raw).not.toContain('legacy-pw-42')
  })
})
