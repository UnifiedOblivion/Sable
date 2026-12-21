// Sable live sessions. Only session status and location leave OpenCode.
import { spawn } from 'node:child_process'

const types = ['session.status', 'session.idle', 'session.execution.failed', 'permission.asked']

async function report(type, data, cwd, signal) {
  if (signal?.aborted || !(types.includes(type) || type === 'session.error')) return
  const id = data?.sessionID ?? data?.info?.id
  if (!id) return
  const state = type === 'session.error' || type === 'session.execution.failed' ? 'Error'
    : type === 'permission.asked' ? 'Waiting'
    : type === 'session.idle' || data.status?.type === 'idle' ? 'Completed' : 'Working'
  await new Promise(resolve => {
    const child = spawn(EXE, ['--agent-hook', 'opencode'], {
      windowsHide: true, stdio: ['pipe', 'ignore', 'ignore'], timeout: 10000, signal
    })
    child.once('error', resolve).once('close', resolve)
    child.stdin.on('error', resolve).end(JSON.stringify({ session_id: id, cwd, state, detail: type }))
  })
}

export default {
  id: 'sable',

  // OpenCode 1.x calls the server plugin once per workspace.
  async server({ directory }) {
    return { event: ({ event }) => report(event.type, event.properties, directory) }
  },

  // OpenCode 2.x supplies a stream spanning multiple workspaces.
  setup({ event }) {
    const controller = new AbortController()
    const { signal } = controller
    const events = event.subscribe({ types, signal })
    async function consume() {
      for await (const item of events) {
        if (signal.aborted) break
        await report(item.type, item.data, item.location?.directory, signal)
      }
    }
    const done = consume().catch(() => {
      if (!signal.aborted) console.warn('Sable session reporting stopped. Check the OpenCode event stream.')
    })
    return () => {
      controller.abort()
      return done
    }
  }
}
