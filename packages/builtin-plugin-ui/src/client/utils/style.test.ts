import type { CNode } from 'css-render'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { PLUGIN_ID } from '../../shared/constants'
import { mountStyle } from './style'

function installDocument() {
  const elements = new Map<string, { setAttribute: ReturnType<typeof vi.fn>, remove: ReturnType<typeof vi.fn> }>()
  const querySelector = vi.fn((selector: string) => {
    const id = /style\[cssr-id="([^"]+)"\]/.exec(selector)?.[1]
    return id === undefined ? null : elements.get(id) ?? null
  })
  vi.stubGlobal('document', { querySelector })

  function makeCNode() {
    const element = {
      setAttribute: vi.fn(),
      remove: vi.fn(),
    }
    const mock = {
      mount: vi.fn((options: { id?: string }) => {
        if (options.id !== undefined)
          elements.set(options.id, element)
        return element
      }),
      unmount: vi.fn((options: { id?: string }) => {
        if (options.id !== undefined)
          elements.delete(options.id)
      }),
    }
    return { cnode: mock as unknown as CNode, element, mock }
  }

  return { makeCNode, querySelector, elements }
}

describe('mountStyle 引用计数与样式去重', () => {
  beforeEach(() => {
    installDocument()
  })

  afterEach(() => {
    vi.unstubAllGlobals()
  })

  it('首次挂载写入 owner 属性并只 mount 一次', () => {
    const { cnode, element } = installDocument().makeCNode()
    const release = mountStyle(cnode, 'style-owner')
    expect(cnode.mount).toHaveBeenCalledTimes(1)
    expect(element.setAttribute).toHaveBeenCalledWith('data-plugin', PLUGIN_ID)
    expect(typeof release).toBe('function')
    release()
  })

  it('自定义 owner 写入 data-plugin', () => {
    const { cnode, element } = installDocument().makeCNode()
    const release = mountStyle(cnode, 'style-custom-owner', 'other-plugin')
    expect(element.setAttribute).toHaveBeenCalledWith('data-plugin', 'other-plugin')
    release()
  })

  it('同一 cnode 二次挂载不重复 mount', () => {
    const { cnode } = installDocument().makeCNode()
    const release1 = mountStyle(cnode, 'style-dedup')
    const release2 = mountStyle(cnode, 'style-dedup')
    expect(cnode.mount).toHaveBeenCalledTimes(1)
    release1()
    release2()
  })

  it('最后一次 release 才 unmount', () => {
    const { cnode, mock } = installDocument().makeCNode()
    const release1 = mountStyle(cnode, 'style-release')
    const release2 = mountStyle(cnode, 'style-release')
    release1()
    expect(mock.unmount).not.toHaveBeenCalled()
    release2()
    expect(mock.unmount).toHaveBeenCalledTimes(1)
    expect(mock.unmount).toHaveBeenCalledWith({ id: 'style-release' })
  })

  it('id 已有 style 元素时先移除旧元素再挂载', () => {
    const env = installDocument()
    const stale = { setAttribute: vi.fn(), remove: vi.fn() }
    env.elements.set('style-existing', stale)
    const { cnode } = env.makeCNode()
    const release = mountStyle(cnode, 'style-existing')
    expect(env.querySelector).toHaveBeenCalledWith('style[cssr-id="style-existing"]')
    expect(stale.remove).toHaveBeenCalledTimes(1)
    expect(cnode.mount).toHaveBeenCalledTimes(1)
    release()
  })

  it('已挂载但样式被外部移除时重新挂载', () => {
    const env = installDocument()
    const { cnode } = env.makeCNode()
    const release1 = mountStyle(cnode, 'style-remount')
    env.elements.delete('style-remount')
    const release2 = mountStyle(cnode, 'style-remount')
    expect(cnode.mount).toHaveBeenCalledTimes(2)
    release1()
    release2()
  })

  it('无 document 时返回 noop，不触碰 cnode', () => {
    const { cnode } = installDocument().makeCNode()
    vi.stubGlobal('document', undefined)
    const release = mountStyle(cnode, 'style-nodom')
    expect(cnode.mount).not.toHaveBeenCalled()
    expect(() => release()).not.toThrow()
  })
})
