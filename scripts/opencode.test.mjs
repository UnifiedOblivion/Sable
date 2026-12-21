import assert from 'node:assert/strict'
import { EventEmitter } from 'node:events'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'

// Exercise the installed template without starting a desktop process.
const template = readFileSync(new URL('../crates/platform-win/src/agents/opencode.mjs', import.meta.url), 'utf8')
const exe = 'C:\\Program Files\\Sable\\sable.exe'
const source = template.replace('EXE', JSON.stringify(exe))
  .replace("import { spawn } from 'node:child_process'", 'const spawn = globalThis.sableTestSpawn')
const sent = []
globalThis.sableTestSpawn = (path, args, options) => {
  assert.equal(path, exe)
  assert.deepEqual(args, ['--agent-hook', 'opencode'])
  assert.equal(options.windowsHide, true)
  const child = new EventEmitter()
  child.stdin = new EventEmitter()
  child.stdin.end = body => {
    sent.push(JSON.parse(body))
    queueMicrotask(() => sent.length === 1 ? child.emit('error', new Error('unavailable')) : child.emit('close', 0))
  }
  return child
}
const { default: plugin } = await import('data:text/javascript;base64,' + Buffer.from(source).toString('base64'))
delete globalThis.sableTestSpawn

test('OpenCode 1.x forwards status and workspace without prompt data', async () => {
  sent.length = 0
  const hooks = await plugin.server({ directory: 'first' })
  for (const type of ['session.status', 'permission.asked', 'session.error', 'session.idle', 'message.updated']) {
    await hooks.event({ event: { type, properties: { info: { id: 'id1' }, prompt: 'private' } } })
  }
  assert.deepEqual(sent.map(x => x.state), ['Working', 'Waiting', 'Error', 'Completed'])
  assert.deepEqual(sent[0], { session_id: 'id1', cwd: 'first', state: 'Working', detail: 'session.status' })
})

test('OpenCode 2.x filters events, reports per workspace and stops on disposal', { timeout: 5000 }, async () => {
  sent.length = 0
  let signal
  const drained = Promise.withResolvers()
  const dispose = plugin.setup({ event: { async *subscribe(options) {
    signal = options.signal
    for (const [type, status] of [
      ['session.status', 'busy'], ['permission.asked'], ['session.execution.failed'],
      ['session.status', 'retry'], ['session.status', 'idle'], ['session.idle']
    ]) {
      assert(options.types.includes(type))
      yield { type, data: { sessionID: 'id2', status: { type: status }, prompt: 'private' },
        location: { directory: 'workspace-' + sent.length } }
    }
    yield { type: 'session.status', data: {} }
    drained.resolve()
    await new Promise(resolve => signal.addEventListener('abort', resolve, { once: true }))
    yield { type: 'session.idle', data: { sessionID: 'late' } }
  } } })
  await drained.promise
  await dispose()
  assert(signal.aborted)
  assert.deepEqual(sent.map(x => x.state), ['Working', 'Waiting', 'Error', 'Working', 'Completed', 'Completed'])
  assert.deepEqual(sent[2], { session_id: 'id2', cwd: 'workspace-2', state: 'Error', detail: 'session.execution.failed' })
})
