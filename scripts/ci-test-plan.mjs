// Build a single portable test tree from Cargo's actual outputs. Tests run at
// the same absolute paths on fresh Windows VMs (including CARGO_BIN_EXE_sable).
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

// Group the expensive modules by measured time. The last group always picks
// up new modules. Only these three binaries need to be split across machines.
const suites = {
  fileops: [
    ['repair', 'tests::trouble::'],
    ['steps', 'tests::steps::', 'tests::alone::'],
    ['stops', 'tests::changes::', 'tests::stops::', 'tests::order::'],
    ['power', 'tests::power::', 'tests::told::', 'tests::found::', 'tests::listed::'],
    ['operations'],
  ],
  platform_win: [
    ['players', 'discovery::', 'hands::player::tests::sure::'],
    ['controls', 'hands::', 'tune::', 'storage::'],
    ['windows'],
  ],
  sable: [
    // Launch the Ask fixture and desktop clock probes in a fresh process
    // and profile, away from the windows and workers of the shell suite.
    ['desktop', 'voice_host::tests::', 'working_desktop::'],
    ['commands', 'access::', 'acts::', 'launcher::'],
    ['moving', 'files_window::moving::'],
    ['browser', 'files_window::', 'steps::', 'side::'],
    ['files', 'files::'],
    ['shell'],
  ],
}

// Repeat these in a fresh profile on the desktop integration VM. Fail if
// a rename makes a check disappear.
const desktopChecks = [
  'files::guest::tests::a_guest_has_the_lowest_rights_that_do',
  'files::guest::tests::whole::the_whole_menu_is_windows_own_with_others_in_it',
  'files_window::menu::tests::law::after_a_full_tour_no_code_of_others_is_in_files',
  'files_window::tests::pictures::whoever_hangs_or_falls_costs_its_own_picture',
  'files_window::tests::places::the_bin_is_read_and_its_acts_are_asked_of_the_engine',
]

function list(exe, cwd, args = []) {
  const output = execFileSync(resolve(exe), ['--list', '--format', 'terse', ...args], {
    cwd, encoding: 'utf8', windowsHide: true,
  })
  return output.trim().split(/\r?\n/).filter(Boolean).map(line => {
    assert.match(line, /: (test|benchmark)$/)
    return line.slice(0, line.lastIndexOf(': '))
  })
}

// Use short native libtest selectors. Each group skips earlier matches,
// including nested names such as steps::files::. Verify the actual libtest
// results, so missing tests and overlapping groups both fail the build.
export function partition(suite, inventory) {
  const names = inventory([])
  assert(names.length && names.length === new Set(names).size, 'Empty or duplicate test inventory: ' + suite)
  const groups = new Map()
  const skips = []
  const selected = []
  for (const [lane, ...patterns] of suites[suite]) {
    const filters = [...patterns, ...skips]
    const matches = inventory(filters)
    if (matches.length) groups.set(lane, filters)
    selected.push(...matches)
    skips.push(...patterns.map(pattern => '--skip=' + pattern))
  }
  assert.deepEqual(selected.sort(), [...names].sort(), 'Test coverage mismatch: ' + suite)
  return groups
}

function prepare(log, bundle) {
  const plan = {}
  const add = (lane, run) => (plan[lane] ??= []).push(run)
  const copy = path => {
    const dest = join(bundle, path)
    mkdirSync(dirname(dest), { recursive: true })
    copyFileSync(path, dest)
  }
  copy('target/debug/examples/odd_menu.dll')
  copy('target/debug/sable.exe')
  const messages = readFileSync(log, 'utf8').trim().split(/\r?\n/).map(line => JSON.parse(line))
  assert.equal(messages.at(-1).reason, 'build-finished')
  assert.equal(messages.at(-1).success, true)
  const seen = new Set()
  // Integration binaries also use the desktop job. A populated job does
  // not prove Cargo produced the corresponding unit test binary.
  const missing = new Set(Object.keys(suites))
  for (const m of messages) {
    if (m.reason !== 'compiler-artifact' || !m.profile.test || !m.executable) continue
    const exe = relative('.', m.executable)
    const cwd = relative('.', dirname(m.manifest_path))
    assert.match(exe, /^target[\\/]debug[\\/]/)
    assert(!seen.has(exe), 'Duplicate test executable: ' + exe)
    seen.add(exe)
    copy(exe)
    const name = m.target.name
    if (!Object.hasOwn(suites, name) || m.target.kind.includes('test')) {
      const lane = ['files_take', 'files_work'].includes(name) ? 'handoff'
        : m.target.kind.includes('test') && cwd.endsWith('host') ? 'desktop' : 'workspace'
      add(lane, { exe, cwd })
      continue
    }
    if (name === 'sable') {
      const filters = ['--exact', ...desktopChecks]
      assert.deepEqual(list(exe, cwd, filters), desktopChecks, 'Missing desktop test')
      add('desktop', { exe, cwd, filters })
    }
    for (const [lane, filters] of partition(name, args => list(exe, cwd, args))) {
      add(lane, { exe, cwd, filters })
    }
    missing.delete(name)
  }
  assert.equal(missing.size, 0, 'Missing suite: ' + [...missing].join(', '))
  writeFileSync(join(bundle, 'test-plan.json'), JSON.stringify(plan))
  console.log('shards=' + JSON.stringify(Object.keys(plan)))
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  prepare(process.argv[2], process.argv[3])
}
