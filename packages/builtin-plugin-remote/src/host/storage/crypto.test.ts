import { Buffer } from 'node:buffer'
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { seal, unseal } from './crypto'
import { remoteDocumentDriver } from './driver'

const statePath = vi.hoisted(() => ({ value: '' }))

vi.mock('../config/runtime', () => ({
  stateDocumentPath: () => statePath.value,
}))

let dir: string
beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), 'dsh-cred-'))
  statePath.value = join(dir, 'machines.json')
})
afterEach(() => {
  rmSync(dir, { recursive: true, force: true })
})

describe('aes-256-gcm 凭据信封加密', () => {
  it('round-trip 还原原文', () => {
    const plain = JSON.stringify({ machines: { m1: { password: 's3cr3t', passphrase: 'p4ss' } } })
    expect(unseal(seal(plain))).toBe(plain)
  })

  it('密文不含明文凭据', () => {
    const sealed = seal('password-s3cr3t-plaintext')
    expect(sealed.startsWith('enc:v1:')).toBe(true)
    expect(sealed).not.toContain('s3cr3t')
    expect(sealed).not.toContain('plaintext')
  })

  it('篡改密文触发 GCM 认证失败', () => {
    const parts = seal('secret').split(':')
    parts[4] = Buffer.from('tampered').toString('base64')
    expect(() => unseal(parts.join(':'))).toThrow()
  })

  it('历史明文原样返回（惰性迁移不破坏存量）', () => {
    const legacy = JSON.stringify({ enabled: true, machines: {} })
    expect(unseal(legacy)).toBe(legacy)
  })

  it('密钥文件 32 字节且独立于状态文档', () => {
    seal('x')
    const keyFile = join(dir, '.credential-key')
    expect(existsSync(keyFile)).toBe(true)
    expect(readFileSync(keyFile).length).toBe(32)
  })
})

describe('remoteDocumentDriver 透明加密落盘', () => {
  it('setItem 落盘为密文，getItem 读回明文', async () => {
    const driver = remoteDocumentDriver()
    const setItem = driver.setItem as (key: string, value: string) => void
    const getItem = driver.getItem as (key: string) => string | null
    const secret = 'super-secret-pw-9911'
    const plain = JSON.stringify({ version: 1, enabled: true, machines: { m1: { password: secret } } })
    setItem('state', plain)
    const raw = readFileSync(statePath.value, 'utf8')
    expect(raw.startsWith('enc:v1:')).toBe(true)
    expect(raw).not.toContain(secret)
    expect(JSON.parse(getItem('state') as string)).toEqual(JSON.parse(plain))
  })

  it('读取历史明文文档原样交上层（惰性迁移）', async () => {
    const legacy = JSON.stringify({ version: 1, enabled: true, machines: { m1: { password: 'legacy-pw' } } })
    writeFileSync(statePath.value, legacy)
    const driver = remoteDocumentDriver()
    const getItem = driver.getItem as (key: string) => string | null
    expect(getItem('state')).toBe(legacy)
  })
})
