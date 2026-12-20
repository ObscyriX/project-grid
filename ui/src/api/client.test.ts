import { afterEach, describe, expect, it, vi } from 'vitest'

import { ApiError, createApi } from './client'

interface Call {
  url: string
  method: string
  headers: Record<string, string>
  body: unknown
}

/** A stand-in for fetch that answers from a queue and records what it was asked. */
function fakeFetch(answers: Array<{ status?: number; body?: unknown; text?: string }>) {
  const calls: Call[] = []
  const impl = async (input: RequestInfo | URL, init?: RequestInit): Promise<Response> => {
    const headers: Record<string, string> = {}
    new Headers(init?.headers).forEach((value, key) => {
      headers[key.toLowerCase()] = value
    })
    calls.push({
      url: String(input),
      method: (init?.method ?? 'GET').toUpperCase(),
      headers,
      body: typeof init?.body === 'string' ? JSON.parse(init.body) : undefined,
    })
    const answer = answers.shift() ?? { status: 200, body: null }
    const status = answer.status ?? 200
    const text = answer.text ?? (answer.body === undefined ? '' : JSON.stringify(answer.body))
    return new Response(status === 204 ? null : text, { status })
  }
  return { calls, fetch: impl as typeof fetch }
}

function api(answers: Parameters<typeof fakeFetch>[0]) {
  const fake = fakeFetch(answers)
  return { calls: fake.calls, api: createApi({ base: 'http://core:8787', token: 'tok', fetch: fake.fetch }) }
}

describe('createApi', () => {
  it('sends the token and returns the parsed answer', async () => {
    const { api: client, calls } = api([{ body: [{ id: 'demo' }] }])
    expect(await client.projects()).toEqual([{ id: 'demo' }])
    expect(calls[0]).toMatchObject({ url: 'http://core:8787/api/projects', method: 'GET' })
    expect(calls[0].headers.authorization).toBe('Bearer tok')
  })

  it('sends bodies as JSON', async () => {
    const { api: client, calls } = api([{ body: { id: 'demo' } }, { body: { id: 'demo' } }, { body: { id: 'w' } }])
    await client.createProject({ name: 'Demo', git: false })
    await client.updateProject('demo', { group: 'g' })
    await client.addCard('demo', { name: 'W', parent: 'main', thinking: 'high' })
    expect(calls.map((c) => [c.method, c.url, c.body])).toEqual([
      ['POST', 'http://core:8787/api/projects', { name: 'Demo', git: false }],
      ['PATCH', 'http://core:8787/api/projects/demo', { group: 'g' }],
      ['POST', 'http://core:8787/api/projects/demo/cards', { name: 'W', parent: 'main', thinking: 'high' }],
    ])
    expect(calls[0].headers['content-type']).toContain('application/json')
  })

  it('builds card addresses and encodes names', async () => {
    const { api: client, calls } = api([{ body: [] }, { status: 202, text: '' }, { status: 204 }, { body: { state: 'idle' } }, { body: { state: 'idle' } }])
    await client.events('my proj', 'a/b', 5)
    await client.sendMessage('demo', 'main', 'hello')
    await client.removeCard('demo', 'main')
    await client.abortCard('demo', 'main')
    await client.stopCard('demo', 'main')
    expect(calls.map((c) => [c.method, c.url])).toEqual([
      ['GET', 'http://core:8787/api/projects/my%20proj/cards/a%2Fb/events?since=5'],
      ['POST', 'http://core:8787/api/projects/demo/cards/main/message'],
      ['DELETE', 'http://core:8787/api/projects/demo/cards/main'],
      ['POST', 'http://core:8787/api/projects/demo/cards/main/abort'],
      ['POST', 'http://core:8787/api/projects/demo/cards/main/stop'],
    ])
    expect(calls[1].body).toEqual({ text: 'hello' })
  })

  it('starts a fresh session for a card', async () => {
    const { api: client, calls } = api([{ body: { state: 'idle', last_seq: 4 } }])
    expect(await client.newSession('demo', 'main')).toEqual({ state: 'idle', last_seq: 4 })
    expect(calls[0]).toMatchObject({
      url: 'http://core:8787/api/projects/demo/cards/main/new-session',
      method: 'POST',
    })
  })

  it('reads the machine resource snapshot', async () => {
    const resources = {
      cpu_percent: 12.5,
      ram_used_bytes: 8_589_934_592,
      ram_total_bytes: 17_179_869_184,
      disk_used_bytes: 100,
      disk_total_bytes: 200,
      net_rx_bytes_per_sec: 1024,
      net_tx_bytes_per_sec: 512,
    }
    const { api: client, calls } = api([{ body: resources }])
    expect(await client.systemResources()).toEqual(resources)
    expect(calls[0]).toMatchObject({ url: 'http://core:8787/api/system/resources', method: 'GET' })
  })

  it('asks for streaming deltas only when told to', async () => {
    const { api: client, calls } = api([{ body: [] }, { body: [] }, { body: [] }])
    await client.events('demo', 'main', 5)
    await client.events('demo', 'main', 5, true)
    await client.events('demo', 'main', 5, false)
    expect(calls.map((c) => c.url.replace('http://core:8787', ''))).toEqual([
      '/api/projects/demo/cards/main/events?since=5',
      '/api/projects/demo/cards/main/events?since=5&include_deltas=true',
      '/api/projects/demo/cards/main/events?since=5&include_deltas=false',
    ])
  })

  it('unwraps text, hashes and lists', async () => {
    const { api: client, calls } = api([
      { body: { text: 'Be brief.' } },
      { body: {} },
      { body: { text: 'Be brief.\n\nRules' } },
      { body: { hash: 'abc1234' } },
      { body: { is_repo: true } },
      { body: { path: '/home', parent: null, dirs: [] } },
      { body: { path: '/x y', parent: '/', dirs: [] } },
      { body: {} },
    ])
    expect(await client.cardFile('demo', 'main', 'prompt')).toBe('Be brief.')
    await client.setPrompt('demo', 'main', 'New')
    expect(await client.systemPrompt('demo', 'main')).toBe('Be brief.\n\nRules')
    expect(await client.gitCommit('demo', 'first')).toBe('abc1234')
    expect(await client.gitAction('demo', 'pull')).toEqual({ is_repo: true })
    await client.listFolders()
    await client.listFolders('/x y')
    await client.setModel('demo', 'main', 'gw', 'big')
    expect(calls.map((c) => [c.method, c.url.replace('http://core:8787', ''), c.body])).toEqual([
      ['GET', '/api/projects/demo/cards/main/files/prompt', undefined],
      ['PUT', '/api/projects/demo/cards/main/files/prompt', { text: 'New' }],
      ['GET', '/api/projects/demo/cards/main/system-prompt', undefined],
      ['POST', '/api/projects/demo/git/commit', { message: 'first' }],
      ['POST', '/api/projects/demo/git/pull', undefined],
      ['GET', '/api/fs', undefined],
      ['GET', '/api/fs?path=%2Fx%20y', undefined],
      ['PUT', '/api/projects/demo/cards/main/model', { provider: 'gw', id: 'big' }],
    ])
  })

  it('sets a card reasoning effort, including back to the default', async () => {
    const { api: client, calls } = api([{ body: { ok: true } }, { body: { ok: true } }])
    await client.setThinking('demo', 'main', 'high')
    await client.setThinking('demo', 'main', null)
    expect(calls.map((c) => [c.method, c.url.replace('http://core:8787', ''), c.body])).toEqual([
      ['PUT', '/api/projects/demo/cards/main/thinking', { thinking: 'high' }],
      ['PUT', '/api/projects/demo/cards/main/thinking', { thinking: null }],
    ])
  })

  it('adds, checks and removes devices', async () => {
    const { api: client, calls } = api([{ body: { id: 'demo' } }, { body: { ok: true, engine: 'pi 1.0', error: null } }, { status: 204 }])
    await client.setDevice('demo', 'build box', { host: 'dev@box', os: 'linux' })
    expect(await client.checkDevice('demo', 'local')).toEqual({ ok: true, engine: 'pi 1.0', error: null })
    await client.removeDevice('demo', 'box')
    expect(calls.map((c) => [c.method, c.url.replace('http://core:8787', ''), c.body])).toEqual([
      ['PUT', '/api/projects/demo/devices/build%20box', { host: 'dev@box', os: 'linux' }],
      ['POST', '/api/projects/demo/devices/local/check', undefined],
      ['DELETE', '/api/projects/demo/devices/box', undefined],
    ])
  })

  it('reads and switches network access', async () => {
    const info = { lan: true, port: 8787, local_url: 'http://127.0.0.1:8787', lan_urls: ['http://192.168.1.20:8787'] }
    const { api: client, calls } = api([{ body: { ...info, lan: false, lan_urls: [] } }, { body: info }])
    expect((await client.serverInfo()).lan).toBe(false)
    expect(await client.setLan(true)).toEqual(info)
    expect(calls.map((c) => [c.method, c.url, c.body])).toEqual([
      ['GET', 'http://core:8787/api/server', undefined],
      ['PUT', 'http://core:8787/api/server', { lan: true }],
    ])
  })

  it('throws the server error text and status', async () => {
    const { api: client } = api([{ status: 409, body: { error: 'the name is already taken: demo' } }, { status: 500, text: 'not json' }])
    const taken = await client.createProject({ name: 'Demo' }).catch((e: unknown) => e)
    expect(taken).toBeInstanceOf(ApiError)
    expect(taken).toMatchObject({ status: 409, message: 'the name is already taken: demo' })
    const broken = await client.projects().catch((e: unknown) => e)
    expect(broken).toBeInstanceOf(ApiError)
    expect((broken as ApiError).status).toBe(500)
    expect((broken as ApiError).message.length).toBeGreaterThan(0)
  })
})

/** A stand-in for WebSocket that the test opens, feeds and closes by hand. */
class FakeSocket {
  static made: FakeSocket[] = []
  onopen: (() => void) | null = null
  onmessage: ((event: { data: string }) => void) | null = null
  onclose: (() => void) | null = null
  onerror: (() => void) | null = null
  closed = false
  readonly url: string

  constructor(url: string) {
    this.url = url
    FakeSocket.made.push(this)
  }

  close() {
    this.closed = true
    this.onclose?.()
  }
}

describe('connect', () => {
  afterEach(() => {
    vi.useRealTimers()
    FakeSocket.made = []
  })

  it('reports events and reconnects after a drop until it is closed', () => {
    vi.useFakeTimers()
    const events: unknown[] = []
    const status: boolean[] = []
    const client = createApi({
      base: 'http://core:8787',
      token: 'to k',
      fetch: fakeFetch([]).fetch,
      WebSocket: FakeSocket as unknown as typeof WebSocket,
    })
    const stop = client.connect((e) => events.push(e), (c) => status.push(c))

    expect(FakeSocket.made).toHaveLength(1)
    expect(FakeSocket.made[0].url).toBe('ws://core:8787/api/ws?token=to%20k')
    FakeSocket.made[0].onopen?.()
    FakeSocket.made[0].onmessage?.({ data: JSON.stringify({ project: 'p', card: 'c', seq: 1, at_ms: 2, event: { type: 'run_started' } }) })
    FakeSocket.made[0].onmessage?.({ data: 'not json' })
    expect(events).toEqual([{ project: 'p', card: 'c', seq: 1, at_ms: 2, event: { type: 'run_started' } }])
    expect(status).toEqual([true])

    FakeSocket.made[0].onclose?.()
    expect(status).toEqual([true, false])
    vi.advanceTimersByTime(1900)
    expect(FakeSocket.made).toHaveLength(1)
    vi.advanceTimersByTime(200)
    expect(FakeSocket.made).toHaveLength(2)
    FakeSocket.made[1].onopen?.()
    expect(status).toEqual([true, false, true])

    stop()
    expect(FakeSocket.made[1].closed).toBe(true)
    vi.advanceTimersByTime(10_000)
    expect(FakeSocket.made).toHaveLength(2)
  })

  it('uses wss for an https address', () => {
    const client = createApi({
      base: 'https://core.example',
      token: 't',
      fetch: fakeFetch([]).fetch,
      WebSocket: FakeSocket as unknown as typeof WebSocket,
    })
    client.connect(() => {}, () => {})()
    expect(FakeSocket.made[0].url).toBe('wss://core.example/api/ws?token=t')
  })
})

describe('approvals, memory and event limits', () => {
  it('calls approval, memory and event limit routes', async () => {
    const f = fakeFetch([
      { status: 200, body: { mode: 'assisted', items: [] } },
      { status: 200, body: { ok: true } },
      { status: 200, body: { mode: 'manual' } },
      { status: 200, body: { text: 'shared note' } },
      { status: 200, body: { ok: true, text: 'shared note\nnew' } },
      { status: 200, body: [] },
    ])
    const client = createApi({ base: 'http://core', token: 't', fetch: f.fetch })

    await expect(client.approvals()).resolves.toEqual({ mode: 'assisted', items: [] })
    await client.decideApproval(7, { decision: 'allow_similar' })
    await expect(client.setApprovalMode('manual')).resolves.toBe('manual')
    await expect(client.projectMemory('demo')).resolves.toBe('shared note')
    await expect(client.promoteMemory('demo', 'new', 'main')).resolves.toBe('shared note\nnew')
    await expect(client.events('demo', 'main', 10, false, 25)).resolves.toEqual([])

    expect(f.calls.map((c) => `${c.method} ${c.url}`)).toEqual([
      'GET http://core/api/approvals',
      'POST http://core/api/approvals/7/decide',
      'PUT http://core/api/settings/approval-mode',
      'GET http://core/api/projects/demo/memory',
      'POST http://core/api/projects/demo/memory/promote',
      'GET http://core/api/projects/demo/cards/main/events?since=10&include_deltas=false&limit=25',
    ])
  })

  it('calls media listing, media URL builder and attachment upload routes', async () => {
    const f = fakeFetch([
      { status: 200, body: { dir: '/media', items: [] } },
      { status: 200, body: { name: 'doc.pdf', path: '/work/attachments/doc.pdf', mime: 'application/pdf', size_bytes: 4 } },
    ])
    const client = createApi({ base: 'http://core', token: 'tok', fetch: f.fetch })

    await expect(client.listMedia('demo', '/media')).resolves.toEqual({ dir: '/media', items: [] })
    expect(client.mediaFileUrl('demo', '/media/a.png')).toBe(
      'http://core/api/projects/demo/media/file?path=%2Fmedia%2Fa.png&token=tok',
    )
    await expect(client.uploadAttachment('demo', 'main', 'doc.pdf', 'JVBERg==')).resolves.toMatchObject({
      name: 'doc.pdf',
      size_bytes: 4,
    })
  })

  it('calls project chat thread routes', async () => {
    const f = fakeFetch([
      { status: 200, body: [] },
      { status: 200, body: { id: 'c1', title: 'Ops', created_ms: 1, updated_ms: 1, messages: [] } },
      { status: 200, body: { id: 'c1', title: 'Ops', created_ms: 1, updated_ms: 1, messages: [] } },
      { status: 200, body: { id: 'c1', title: 'Renamed', created_ms: 1, updated_ms: 2, messages: [] } },
      { status: 200, body: { id: 'c1', title: 'Renamed', created_ms: 1, updated_ms: 3, messages: [{ role: 'user', text: 'status', at_ms: 3 }] } },
      { status: 204 },
    ])
    const client = createApi({ base: 'http://core', token: 't', fetch: f.fetch })

    await expect(client.projectChats('demo')).resolves.toEqual([])
    await expect(client.createProjectChat('demo', 'Ops')).resolves.toMatchObject({ id: 'c1', title: 'Ops' })
    await expect(client.projectChat('demo', 'c1')).resolves.toMatchObject({ id: 'c1' })
    await expect(client.renameProjectChat('demo', 'c1', 'Renamed')).resolves.toMatchObject({ title: 'Renamed' })
    await expect(client.sendProjectChatMessage('demo', 'c1', 'status')).resolves.toMatchObject({ id: 'c1' })
    await client.deleteProjectChat('demo', 'c1')

    expect(f.calls.map((c) => `${c.method} ${c.url}`)).toEqual([
      'GET http://core/api/projects/demo/chats',
      'POST http://core/api/projects/demo/chats',
      'GET http://core/api/projects/demo/chats/c1',
      'PATCH http://core/api/projects/demo/chats/c1',
      'POST http://core/api/projects/demo/chats/c1/messages',
      'DELETE http://core/api/projects/demo/chats/c1',
    ])
  })
})
