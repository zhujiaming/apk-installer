import test from 'node:test';
import assert from 'node:assert/strict';
import { reconcile, describe, canRepeat } from '../ui/model.js';
const a = {serial: 'A', state: 'device'}, b = {serial: 'B', state: 'device'};
const locked = {serial: 'C', state: 'unauthorized'};
test('select the only authorized device and keep manual choices across refresh', () => {
  assert.deepEqual([...reconcile([a, locked], new Set(), [])], ['A']);
  assert.deepEqual([...reconcile([a, b], new Set(['A']), [a])], ['A']);
  assert.equal(reconcile([a], new Set(), [a]).size, 0);
});
test('a disconnected target is never silently replaced', () => {
  assert.equal(reconcile([b], new Set(['A']), [a,b]).size, 0);
  assert.equal(reconcile([locked], new Set(['C']), [a]).size, 0);
  assert.equal(canRepeat(true, ['A','B'], new Set(['B'])), false);
  assert.equal(canRepeat(false, ['A'], new Set(['A'])), false);
  assert.equal(canRepeat(true, ['A'], new Set(['A'])), true);
});
test('display paths without treating spaces or punctuation as syntax', () => {
  assert.deepEqual(describe('C:\\测试 包\\test & foo.APK', 2097152), {name:'test & foo.APK', folder:'C:\\测试 包\\', size:'2.0 MB'});
  assert.equal(describe('/tmp/游戏.apk', 1025).size, '2 KB');
});
