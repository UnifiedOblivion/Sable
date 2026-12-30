import assert from 'node:assert/strict'
import { test } from 'node:test'
import { batches, partition } from './ci-test-plan.mjs'

test('overlapping patterns and new modules run exactly once', () => {
  const examples = {
    platform_win: ['hands::player::tests::sure::a', 'hands::player::tests::b', 'new::c'],
    fileops: ['tests::trouble::a', 'tests::steps::b', 'tests::new::c'],
    sable: ['files::guest::a', 'files_window::tests::b', 'new::c'],
  }
  for (const [suite, names] of Object.entries(examples)) {
    const groups = partition(suite, names)
    assert.equal(groups.size, 3)
    assert.deepEqual([...groups.values()].flat().sort(), [...names].sort())
  }
})

test('empty or duplicated test inventories fail the build', () => {
  assert.throws(() => partition('sable', []), /Empty or duplicate/)
  assert.throws(() => partition('fileops', ['same', 'same']), /Empty or duplicate/)
})

test('long exact filters fit Windows process arguments without losing the tail', () => {
  const names = Array.from({ length: 1600 }, (_, i) => 'long_module::test_case_' + i)
  const calls = batches(names)
  assert(calls.length > 1)
  assert.deepEqual(calls.flat(), names)
  for (const call of calls) {
    assert(call.length && call.join(' ').length + 2 * call.length <= 28000)
  }
})
