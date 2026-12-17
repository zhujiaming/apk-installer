import test from 'node:test';
import assert from 'node:assert/strict';
import { messages, preference } from '../ui/i18n.js';

test('use system language unless there is an explicit supported preference', () => {
  for (const v of [null, '', 'system', 'fr', 'toString']) assert.equal(preference(v), null);
  for (const v of ['zh', 'en']) assert.equal(preference(v), v);
});

test('both languages cover the same actions, states and messages', () => {
  const { zh, en } = messages;
  assert.deepEqual(Object.keys(zh).sort(), Object.keys(en).sort());
  assert.deepEqual(Object.keys(zh.states).sort(), Object.keys(en.states).sort());
  for (const key of Object.keys(zh)) assert.equal(typeof zh[key], typeof en[key]);
  assert.equal(en.selected(1), '1 device selected');
  assert.equal(en.success(2), 'Installed on 2 devices');
  assert.equal(en.summary(1, 0), '1 failed · View log');
  assert.equal(en.summary(0, 2), '2 cancelled · View log');
  assert.equal(zh.summary(1, 2), '1 台失败，2 台取消，点击查看日志');
});
