import { afterEach, describe, expect, it, vi } from 'vitest'

import { ApiError, createApi } from './client'

interface Call {
  url: string
  method: string
  headers: Record<string, string>
  body: unknown
  signal?: AbortSignal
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
      signal: init?.signal ?? undefined,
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

  it('deletes a project with no body', async () => {
    const { api: client, calls } = api([{ status: 204 }])
    await client.deleteProject('my proj')
    expect(calls.map((c) => [c.method, c.url, c.body])).toEqual([
      ['DELETE', 'http://core:8787/api/projects/my%20proj', undefined],
    ])
    expect(calls[0].headers.authorization).toBe('Bearer tok')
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

  it('reads structural and metric Running snapshots and stops an opaque process ID', async () => {
    const running = {
      generated_ms: 1,
      shells: [],
      background: [],
      engines: [],
      recent: [],
    }
    const { api: client, calls } = api([
      { body: running },
      { body: running },
      { status: 204 },
    ])
    expect(await client.getRunning()).toEqual(running)
    expect(await client.getRunning(true)).toEqual(running)
    await client.stopBackgroundProcess('background/one two')
    expect(calls.map((call) => [call.method, call.url, call.body])).toEqual([
      ['GET', 'http://core:8787/api/running', undefined],
      ['GET', 'http://core:8787/api/running?metrics=true', undefined],
      [
        'POST',
        'http://core:8787/api/running/processes/background%2Fone%20two/stop',
        undefined,
      ],
    ])
    expect(calls.every((call) => call.headers.authorization === 'Bearer tok')).toBe(true)
  })

  it('keeps Running stop errors visible without accepting a PID', async () => {
    const { api: client } = api([
      { status: 404, body: { error: 'process is not tracked' } },
      { status: 500, body: { error: '2 matching processes could not be ended', remaining: 2 } },
    ])
    const missing = await client
      .stopBackgroundProcess('opaque-only')
      .catch((caught: unknown) => caught)
    expect(missing).toBeInstanceOf(ApiError)
    expect(missing).toMatchObject({ status: 404, message: 'process is not tracked' })

    const remaining = await client
      .stopBackgroundProcess('another-id')
      .catch((caught: unknown) => caught)
    expect(remaining).toBeInstanceOf(ApiError)
    expect(remaining).toMatchObject({
      status: 500,
      message: '2 matching processes could not be ended',
    })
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

  it('reads, saves and resets global and project prompt sections', async () => {
    const catalog = { sections: [] }
    const changed = {
      key: 'ask_first',
      title: 'Ask first',
      help: 'Questions before assumptions.',
      editable: true,
      placeholders: [],
      default_text: 'Default.',
      global_text: 'Global.',
      project_text: null,
      source: 'global',
      text: 'Global.',
    }
    const { api: client, calls } = api([
      { body: catalog },
      { body: catalog },
      { body: changed },
      { body: changed },
      { body: changed },
      { body: changed },
    ])

    expect(await client.globalPrompts()).toEqual(catalog)
    expect(await client.projectPrompts('my project')).toEqual(catalog)
    await client.saveGlobalPrompt('ask_first', 'Global.')
    await client.resetGlobalPrompt('ask_first')
    await client.saveProjectPrompt('my project', 'ask first', 'Project.')
    await client.resetProjectPrompt('my project', 'ask first')

    expect(calls.map((c) => [c.method, c.url.replace('http://core:8787', ''), c.body])).toEqual([
      ['GET', '/api/prompts', undefined],
      ['GET', '/api/projects/my%20project/prompts', undefined],
      ['PUT', '/api/prompts/ask_first', { text: 'Global.' }],
      ['DELETE', '/api/prompts/ask_first', undefined],
      ['PUT', '/api/projects/my%20project/prompts/ask%20first', { text: 'Project.' }],
      ['DELETE', '/api/projects/my%20project/prompts/ask%20first', undefined],
    ])
  })

  it('keeps prompt API errors visible', async () => {
    const { api: client } = api([
      { status: 400, body: { error: 'notes is missing {notes_detail}' } },
    ])
    const error = await client
      .saveGlobalPrompt('notes', '{notes} {plan}')
      .catch((caught: unknown) => caught)
    expect(error).toBeInstanceOf(ApiError)
    expect(error).toMatchObject({
      status: 400,
      message: 'notes is missing {notes_detail}',
    })
  })

  it('uses exact task and task-group routes and bodies', async () => {
    const group = { id: 'g1', name: 'Feature', order: 1, archive_after_hours: 24, created_at_ms: 1, updated_at_ms: 1, archived_at_ms: null, restored_at_ms: null, progress: { done: 0, skipped: 0, total: 0 }, tasks: [] }
    const task = { id: 't1', group_id: 'g1', title: 'Build', details: '', kind: 'command', target: null, state: 'ready', depends_on: [], related: [], order: 1, created_at_ms: 1, updated_at_ms: 1, started_at_ms: null, answered_at_ms: null, finished_at_ms: null, result: null, error: null, session_id: 'task-t1', card_id: null, attempt_no: 0, source: 'page', source_lead_id: null, command: { line: 'npm test', script: null, working_dir: '.', timeout_seconds: 300 }, waiting_detail: null }
    const { api: client, calls } = api([
      { body: group },
      { body: { groups: [group] } },
      { body: group },
      { body: task },
      { body: { tasks: [task] } },
      { body: task },
      { body: task },
      { body: task },
    ])
    await client.createTaskGroup('demo', { name: 'Feature', archive_after_hours: 24 })
    expect(await client.taskGroups('demo')).toEqual([group])
    await client.archiveTaskGroup('demo', 'g1')
    await client.createTask('demo', { group_id: 'g1', title: 'Build', details: '', kind: 'command', target: null, command: { line: 'npm test', script: null, working_dir: '.', timeout_seconds: 300 }, source: 'page' })
    expect(await client.tasks('demo', { group_id: 'g1', state: 'ready', archived: false })).toEqual([task])
    await client.linkTask('demo', 't1', 't0')
    await client.doneTask('demo', 't1', 'ok')
    await client.skipTask('demo', 't1')
    expect(calls.map((call) => [call.method, call.url.replace('http://core:8787', ''), call.body])).toEqual([
      ['POST', '/api/projects/demo/task-groups', { name: 'Feature', archive_after_hours: 24 }],
      ['GET', '/api/projects/demo/task-groups', undefined],
      ['POST', '/api/projects/demo/task-groups/g1/archive', undefined],
      ['POST', '/api/projects/demo/tasks', { group_id: 'g1', title: 'Build', details: '', kind: 'command', target: null, command: { line: 'npm test', script: null, working_dir: '.', timeout_seconds: 300 }, source: 'page' }],
      ['GET', '/api/projects/demo/tasks?group_id=g1&state=ready', undefined],
      ['POST', '/api/projects/demo/tasks/t1/dependencies/t0', undefined],
      ['POST', '/api/projects/demo/tasks/t1/done', { result: 'ok' }],
      ['POST', '/api/projects/demo/tasks/t1/skip', undefined],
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

  describe('engine, provider and gateway administration', () => {
    /*
     * engineStatus(): Promise<EngineStatus>
     * installEngine(): Promise<EngineStatus>; parsed even on 202
     * removeEngine(): Promise<void>
     * providers(): Promise<ProviderStatus[]>
     * saveProviderToken(id: string, token: string): Promise<ProviderStatus>
     * removeProviderToken(id: string): Promise<void>
     * createGateway(body: GatewayBody): Promise<ProviderStatus>
     * updateGateway(id: string, body: GatewayBody): Promise<ProviderStatus>
     * refreshGateway(id: string): Promise<ProviderStatus>
     * removeGateway(id: string): Promise<void>
     */
    it('reads, starts and removes the portable engine, including 202 and 204', async () => {
      const missing = {
        state: 'missing',
        required_version: '1.12.0',
        installed_version: null,
        node: { ok: true, version: '26.0.0', minimum: '22.19.0', error: null },
        error: null,
      }
      const installing = { ...missing, state: 'installing' }
      const f = fakeFetch([
        { body: missing },
        { status: 202, body: installing },
        { status: 204 },
      ])
      const client = createApi({ base: 'http://core', token: 'server-token', fetch: f.fetch })

      await expect(client.engineStatus()).resolves.toEqual(missing)
      await expect(client.installEngine()).resolves.toEqual(installing)
      await expect(client.removeEngine()).resolves.toBeUndefined()
      expect(f.calls.map((call) => [call.method, call.url, call.body])).toEqual([
        ['GET', 'http://core/api/engine', undefined],
        ['POST', 'http://core/api/engine/install', undefined],
        ['DELETE', 'http://core/api/engine', undefined],
      ])
      expect(f.calls.every((call) => call.headers.authorization === 'Bearer server-token')).toBe(true)
    })

    it('lists providers and saves or removes a built-in credential without putting the token in the URL', async () => {
      const listed = [
        { kind: 'builtin', id: 'anthropic', name: 'Anthropic', address: null, signed_in: false, model_count: null },
      ]
      const saved = { id: 'open router', name: 'OpenRouter', signed_in: true }
      const f = fakeFetch([{ body: listed }, { body: saved }, { status: 204 }])
      const client = createApi({ base: 'http://core', token: 'server-token', fetch: f.fetch })
      const providerToken = 'provider-secret-123'

      await expect(client.providers()).resolves.toEqual(listed)
      await expect(client.saveProviderToken('open router', providerToken)).resolves.toEqual(saved)
      await expect(client.removeProviderToken('open router')).resolves.toBeUndefined()

      expect(f.calls.map((call) => [call.method, call.url, call.body])).toEqual([
        ['GET', 'http://core/api/providers', undefined],
        ['PUT', 'http://core/api/providers/open%20router/credential', { token: providerToken }],
        ['DELETE', 'http://core/api/providers/open%20router/credential', undefined],
      ])
      expect(f.calls.every((call) => !call.url.includes(providerToken))).toBe(true)
      expect(f.calls.every((call) => !Object.values(call.headers).some((value) => value.includes(providerToken)))).toBe(true)
      expect(f.calls.every((call) => call.headers.authorization === 'Bearer server-token')).toBe(true)
    })

    it('creates, edits, refreshes and removes custom gateways', async () => {
      const gateway = {
        kind: 'gateway',
        id: 'gw 1',
        name: 'Company models',
        address: 'https://models.example/v1',
        signed_in: true,
        model_count: 7,
      }
      const f = fakeFetch([
        { status: 201, body: gateway },
        { body: { ...gateway, name: 'Updated' } },
        { body: gateway },
        { status: 204 },
      ])
      const client = createApi({ base: 'http://core', token: 'server-token', fetch: f.fetch })
      const body = { name: 'Company models', address: 'https://models.example/v1', token: 'gateway-secret' }

      await expect(client.createGateway(body)).resolves.toEqual(gateway)
      await expect(client.updateGateway('gw 1', body)).resolves.toMatchObject({ name: 'Updated' })
      await expect(client.refreshGateway('gw 1')).resolves.toEqual(gateway)
      await expect(client.removeGateway('gw 1')).resolves.toBeUndefined()

      expect(f.calls.map((call) => [call.method, call.url.replace('http://core', ''), call.body])).toEqual([
        ['POST', '/api/providers/gateways', body],
        ['PUT', '/api/providers/gateways/gw%201', body],
        ['POST', '/api/providers/gateways/gw%201/refresh', undefined],
        ['DELETE', '/api/providers/gateways/gw%201', undefined],
      ])
      expect(f.calls.every((call) => !call.url.includes(body.token))).toBe(true)
      expect(f.calls.every((call) => call.headers.authorization === 'Bearer server-token')).toBe(true)
    })
  })

  describe('project chat data', () => {
    /*
     * projectChat(project: string, chatId: string, size?: number): Promise<ProjectChat>
     * sendProjectChatMessage(project, chatId, text, options?: {retry?: boolean}): Promise<ProjectChat>
     * sendProjectChatMessageStream(project, chatId, text,
     *   handlers: {onThinkingDelta?, onTextDelta?, retry?: boolean},
     *   signal?: AbortSignal) returns
     *   Promise<{chat: ProjectChat, outcome: ProjectChatOutcome, aborted: boolean}>
     *   and throws ApiError with outcome plus optional chat for SSE error events.
     * abortProjectChat(project: string, chatId: string): Promise<{aborted:boolean}>
     */
    it('reads a tail page with the requested size', async () => {
      const chat = { id: 'c 1', title: 'Chat', created_ms: 1, updated_ms: 2, messages: [] }
      const f = fakeFetch([{ body: chat }])
      const client = createApi({ base: 'http://core', token: 't', fetch: f.fetch })

      await expect(client.projectChat('my project', 'c 1', 50)).resolves.toEqual(chat)
      expect(f.calls[0]).toMatchObject({
        url: 'http://core/api/projects/my%20project/chats/c%201?limit=50',
        method: 'GET',
        headers: { authorization: 'Bearer t' },
      })
    })

    it.each([
      ['completed', false],
      ['stopped', true],
    ] as const)('parses a %s done event and outcome from the stream', async (outcome, aborted) => {
      const chat = { id: 'c1', title: 'Chat', created_ms: 1, updated_ms: 2, messages: [] }
      const f = fakeFetch([{
        text: [
          'event: thinking_delta',
          'data: {"text":"checking"}',
          '',
          'event: text_delta',
          'data: {"text":"done"}',
          '',
          'event: done',
          `data: ${JSON.stringify({ chat, outcome })}`,
          '',
        ].join('\n'),
      }])
      const client = createApi({ base: 'http://core', token: 't', fetch: f.fetch })
      const thinking: string[] = []
      const text: string[] = []

      const result = await client.sendProjectChatMessageStream(
        'demo',
        'c1',
        'status',
        { onThinkingDelta: (value) => thinking.push(value), onTextDelta: (value) => text.push(value) },
      )

      expect(result).toEqual({ chat, outcome, aborted })
      expect(thinking).toEqual(['checking'])
      expect(text).toEqual(['done'])
      expect(f.calls[0]).toMatchObject({
        method: 'POST',
        url: 'http://core/api/projects/demo/chats/c1/messages/stream',
        body: { text: 'status' },
        headers: { authorization: 'Bearer t' },
      })
    })

    it.each([
      ['a normal send', undefined, { text: 'again' }],
      ['a retry', true, { text: 'again', retry: true }],
      ['an explicitly non-retry send', false, { text: 'again' }],
    ] as const)('sends the exact streamed body for %s', async (_name, retry, body) => {
      const chat = { id: 'c1', title: 'Chat', created_ms: 1, updated_ms: 2, messages: [] }
      const f = fakeFetch([{
        text: `event: done\ndata: ${JSON.stringify({ chat, outcome: 'completed' })}\n\n`,
      }])
      const client = createApi({ base: 'http://core', token: 't', fetch: f.fetch })
      const handlers = retry === undefined ? {} : { retry }

      await client.sendProjectChatMessageStream('demo', 'c1', 'again', handlers)

      expect(f.calls[0].body).toEqual(body)
    })

    it.each([
      ['a normal send', undefined, { text: 'again' }],
      ['a retry', true, { text: 'again', retry: true }],
      ['an explicitly non-retry send', false, { text: 'again' }],
    ] as const)('sends the exact non-streamed body for %s', async (_name, retry, body) => {
      const chat = { id: 'c1', title: 'Chat', created_ms: 1, updated_ms: 2, messages: [] }
      const f = fakeFetch([{ body: chat }])
      const client = createApi({ base: 'http://core', token: 't', fetch: f.fetch })
      const options = retry === undefined ? undefined : { retry }

      await client.sendProjectChatMessage('demo', 'c1', 'again', options)

      expect(f.calls[0].body).toEqual(body)
    })

    it.each(['failed', 'timed_out'] as const)('rejects an SSE %s terminal event with its saved outcome', async (outcome) => {
      const chat = { id: 'c1', title: 'Chat', created_ms: 1, updated_ms: 2, messages: [] }
      const f = fakeFetch([{
        text: `event: error\ndata: ${JSON.stringify({ error: 'provider unavailable', outcome, chat })}\n\n`,
      }])
      const client = createApi({ base: 'http://core', token: 't', fetch: f.fetch })

      const error = await client.sendProjectChatMessageStream(
        'demo',
        'c1',
        'status',
        {},
      ).catch((reason: unknown) => reason as ApiError & { outcome: string; chat?: unknown })

      expect(error).toBeInstanceOf(ApiError)
      expect(error).toMatchObject({ message: 'provider unavailable', outcome, chat })
    })

    it('rejects a stream that ends without a terminal event', async () => {
      const f = fakeFetch([{ text: 'event: text_delta\ndata: {"text":"half a reply"}\n\n' }])
      const client = createApi({ base: 'http://core', token: 't', fetch: f.fetch })

      const error = await client.sendProjectChatMessageStream('demo', 'c1', 'status', {})
        .catch((reason: unknown) => reason)

      expect(error).toBeInstanceOf(ApiError)
      expect((error as ApiError).message).toMatch(/stream.*end/i)
    })

    it('aborts a turn and passes through an abort signal on the stream', async () => {
      const chat = { id: 'c1', title: 'Chat', created_ms: 1, updated_ms: 2, messages: [] }
      const f = fakeFetch([
        { text: `event: done\ndata: ${JSON.stringify({ chat, outcome: 'completed' })}\n\n` },
        { body: { aborted: true } },
      ])
      const client = createApi({ base: 'http://core', token: 't', fetch: f.fetch })
      const controller = new AbortController()

      await client.sendProjectChatMessageStream('demo', 'c1', 'status', {}, controller.signal)
      await expect(client.abortProjectChat('demo', 'c1')).resolves.toEqual({ aborted: true })

      expect(f.calls[0].body).toEqual({ text: 'status' })
      expect(f.calls[0].signal).toBe(controller.signal)
      expect(f.calls[1]).toMatchObject({
        method: 'POST',
        url: 'http://core/api/projects/demo/chats/c1/abort',
        body: undefined,
        headers: { authorization: 'Bearer t' },
      })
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
