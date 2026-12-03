import { Buffer } from 'node:buffer'
import { createCipheriv, createDecipheriv, randomBytes } from 'node:crypto'
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'pathe'
import { stateDocumentPath } from '../config/runtime'

const PREFIX = 'enc:v1'
const KEY_BYTES = 32
const keyCache = new Map<string, Buffer>()

function keyPath(): string {
  return join(dirname(stateDocumentPath()), '.credential-key')
}

function loadKey(create: boolean): Buffer {
  const file = keyPath()
  const cached = keyCache.get(file)
  if (cached !== undefined)
    return cached
  if (existsSync(file)) {
    const key = readFileSync(file)
    if (key.length !== KEY_BYTES)
      throw new TypeError('凭据密钥文件损坏：长度非法')
    keyCache.set(file, key)
    return key
  }
  if (!create)
    throw new TypeError('凭据密钥缺失，无法解密已加密的状态文档')
  const key = randomBytes(KEY_BYTES)
  mkdirSync(dirname(file), { recursive: true, mode: 0o700 })
  writeFileSync(file, key, { mode: 0o600, flag: 'wx' })
  keyCache.set(file, key)
  return key
}

export function seal(plain: string): string {
  const iv = randomBytes(12)
  const cipher = createCipheriv('aes-256-gcm', loadKey(true), iv)
  const encrypted = Buffer.concat([cipher.update(plain, 'utf8'), cipher.final()])
  const tag = cipher.getAuthTag()
  return [PREFIX, iv.toString('base64'), tag.toString('base64'), encrypted.toString('base64')].join(':')
}

export function unseal(text: string): string {
  if (!text.startsWith(PREFIX + ':'))
    return text
  const parts = text.split(':')
  if (parts.length !== 5)
    throw new TypeError('凭据密文格式非法')
  const [, , iv, tag, encrypted] = parts
  const decipher = createDecipheriv('aes-256-gcm', loadKey(false), Buffer.from(iv, 'base64'))
  decipher.setAuthTag(Buffer.from(tag, 'base64'))
  return Buffer.concat([decipher.update(Buffer.from(encrypted, 'base64')), decipher.final()]).toString('utf8')
}
