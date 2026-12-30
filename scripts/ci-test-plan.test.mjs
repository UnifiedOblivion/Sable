import assert from 'node:assert/strict'
import { test } from 'node:test'
import { partition } from './ci-test-plan.mjs'

// Exercise the grouping logic without a Rust toolchain. CI also asks the
// compiled harness for its full list and every filtered list.
function inventory(names) {
  return args => {
    const filters = args.filter(arg => !arg.startsWith('--skip='))
    const skips = args.filter(arg => arg.startsWith('--skip=')).map(arg => arg.slice(7))
    return names.filter(name =>
      (!filters.length || filters.some(f => name.includes(f))) && !skips.some(s => name.includes(s)))
  }
}

test('nested names run in the first matching group and new modules stay covered', () => {
  const list = inventory(['steps::files::example', 'files::example', 'new::example'])
  const groups = partition('sable', list)
  assert.deepEqual(list(groups.get('browser')), ['steps::files::example'])
  assert.deepEqual(list(groups.get('files')), ['files::example'])
  assert.deepEqual(list(groups.get('shell')), ['new::example'])
})

test('desktop timing and Ask start outside the long-lived shell process', () => {
  const probes = [
    'voice_host::tests::a_review_of_ask_ends_with_the_run',
    'working_desktop::a_desktop_draws_what_changed_and_what_can_be_seen',
  ]
  // Any argument containing "proof" puts the voice library in proof mode
  // and disables discovery, even when that argument is a test name.
  const other = 'weather::tests::no_network_or_polling_in_tests_proofs_or_disabled_mode'
  const list = inventory([...probes, other])
  const groups = partition('sable', list)
  assert(groups.has('desktop'))
  assert(!groups.get('desktop').some(arg => arg.includes('proof')))
  assert.deepEqual(list(groups.get('desktop')), probes)
  assert.deepEqual(list(groups.get('shell')), [other])
})

test('invalid inventories, duplicate coverage and dropped tests fail the build', () => {
  assert.throws(() => partition('sable', () => []), /Empty or duplicate/)
  assert.throws(() => partition('fileops', () => ['same', 'same']), /Empty or duplicate/)
  assert.throws(() => partition('fileops', () => ['same']), /coverage mismatch/)
  assert.throws(() => partition('platform_win', args => args.length ? [] : ['lost']), /coverage mismatch/)
})

test('secondary logon command stays short as the shell suite grows', () => {
  const names = Array.from({ length: 1600 }, (_, i) => 'new_module::test_case_' + i)
  const groups = partition('sable', inventory(names))
  assert(groups.get('shell').join(' ').length < 512)
})
