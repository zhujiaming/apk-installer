import { reconcile, describe, canRepeat } from './model.js';
import { messages, preference } from './i18n.js';

const { core: { invoke }, event: { listen } } = window.__TAURI__;
const $ = id => document.getElementById(id);
let devices = [], selected = new Set(), file = null, pending = null;
let busy = false, loading = false, refreshJob, adbError = '', sequence = 0;
let result = '', tone = '', adbHint = '';
let lang, t;
const entries = [];
const call = (command, args) => invoke(command, { ...args, lang });

// Keep message formatters so switching languages also updates earlier log entries.
// File names, device identifiers and diagnostics from ADB remain verbatim.
const render = message => typeof message === 'function' ? message(t) : message;

function drawLog() {
  const list = $('history');
  list.replaceChildren();
  if (!entries.length) {
    const empty = document.createElement('li');
    empty.className = 'placeholder';
    empty.textContent = t.noLogs;
    list.append(empty);
  }
  for (const { time, message, kind } of entries) {
    const item = document.createElement('li');
    const stamp = document.createElement('time');
    stamp.textContent = time.toLocaleTimeString(document.documentElement.lang, { hour12: false });
    item.className = kind;
    item.append(stamp, render(message));
    list.append(item);
  }
}
function record(message, kind = '') {
  entries.unshift({ time: new Date(), message, kind });
  if (entries.length > 150) entries.pop();
  if (!$('history').hidden) drawLog();
}
function feedback(message, kind = '') {
  result = message;
  tone = kind;
  if (message) record(message, kind);
  update();
}
function update() {
  const online = devices.filter(d => d.state === 'device').length;
  $('count').textContent = devices.length ? t.devices + ' · ' + devices.length : t.devices;
  $('all').hidden = online < 2;
  $('all').textContent = online === selected.size ? t.none : t.all;
  $('all').disabled = $('settings').disabled = busy;
  $('install').disabled = busy || loading || !file || !selected.size || !!adbError;
  $('install').textContent = busy ? t.busy : t.install(selected.size);
  const hint = !file ? t.waiting : !online ? t.authorize : !selected.size ? t.pick : t.selected(selected.size);
  $('status').textContent = adbError ? t.adbError : render(result) || hint;
  $('status').className = adbError ? 'error' : tone;
  $('log').title = t.viewLog + ' · ' + $('status').textContent;
}
function drawSettings() {
  $('heading').textContent = $('options').hidden ? t.log : t.settings;
  $('languageLabel').textContent = t.language;
  $('autoLabel').textContent = t.auto;
  if ($('reset').hidden) $('adb').textContent = t.builtIn;
  $('hint').textContent = render(adbHint) || (/Mac/i.test(navigator.platform) ? t.defaultMac : t.defaultWin);
}
async function setLanguage(value) {
  const choice = preference(value);
  $('language').disabled = true;
  try {
    lang = await invoke('set_language', { preference: choice });
  } catch {
    lang = choice || (/^zh\b/i.test(navigator.language) ? 'zh' : 'en');
  } finally {
    $('language').disabled = false;
  }
  t = messages[lang];
  document.documentElement.lang = lang === 'zh' ? 'zh-CN' : 'en';
  document.title = t.app;
  $('language').value = choice || 'system';
  for (const id of ['back', 'drop', 'system', 'caution', 'reset', 'custom']) $(id).textContent = t[id];
  for (const id of ['settings', 'refresh']) {
    $(id).title = t[id];
    $(id).setAttribute('aria-label', t[id]);
  }
  $('devices').setAttribute('aria-label', t.devices);
  if (!file) {
    $('file').title = $('name').textContent = t.choose;
    $('path').textContent = t.drag;
  }
  $('choose').textContent = file ? t.change : t.browse;
  drawSettings();
  if (!$('history').hidden) drawLog();
  drawDevices();
}
$('language').onchange = () => {
  const value = $('language').value;
  try {
    if (preference(value)) localStorage.setItem('language', value);
    else localStorage.removeItem('language');
  } catch { /* The current session still works if storage is disabled. */ }
  setLanguage(value);
};
function drawDevices() {
  const list = $('devices');
  const scroll = list.scrollTop;
  list.replaceChildren();
  if (!devices.length) {
    const empty = document.createElement('div');
    empty.className = 'empty';
    empty.textContent = adbError ? t.checkAdb : t.connect;
    list.append(empty);
  }
  for (const { serial, model, state } of devices) {
    const row = document.createElement('label');
    const status = Object.prototype.hasOwnProperty.call(t.states, state) ? t.states[state] : state;
    row.title = [model, serial, status].join('  ');
    if (state !== 'device') row.className = 'inactive';
    const box = document.createElement('input');
    box.type = 'checkbox';
    box.checked = selected.has(serial);
    box.disabled = busy || state !== 'device';
    box.onchange = () => {
      if (box.checked) selected.add(serial); else selected.delete(serial);
      feedback('');
    };
    row.append(box);
    for (const [key, text] of [['model', model || serial], ['serial', model ? serial : ''], ['state', status]]) {
      const span = document.createElement('span');
      span.className = key;
      span.textContent = text;
      row.append(span);
    }
    list.append(row);
  }
  list.scrollTop = scroll;
  update();
}
function refresh() {
  if (refreshJob) return refreshJob;
  refreshJob = (async () => {
    let next = [], error = '';
    try { next = await call('devices'); } catch (e) { error = String(e); }
    if (error !== adbError || JSON.stringify(next) !== JSON.stringify(devices)) {
      if (error) record(error, 'error');
      adbError = error;
      const kept = reconcile(next, selected, devices);
      if ([...selected].some(id => !kept.has(id))) {
        $('auto').checked = false;
        if (!busy) { result = ''; tone = ''; }
      }
      selected = kept;
      devices = next;
      drawDevices();
    }
  })().finally(() => { refreshJob = null; });
  return refreshJob;
}
function panel(mode) {
  $('panel').hidden = !mode;
  $('home').hidden = !!mode;
  $('options').hidden = mode !== 'settings';
  $('history').hidden = mode !== 'log';
  drawSettings();
  if (mode === 'log') drawLog();
}
async function openFile(path, external = false) {
  if (!path) return;
  panel();
  const request = { path, targets: external && file && $('auto').checked ? [...selected] : [] };
  if (busy) {
    pending = request;
    feedback(m => m.queued);
  } else await applyFile(request);
}
async function applyFile({ path, targets }) {
  const id = ++sequence;
  loading = true;
  update();
  try {
    const size = await call('apk_size', { path });
    if (id !== sequence) return;
    file = { path, ...describe(path, size) };
    $('name').textContent = file.name;
    $('path').textContent = `${file.size} · ${file.folder}`;
    $('file').title = path;
    $('choose').textContent = t.change;
    feedback('');
    if (targets.length) await refresh();
  } catch (e) {
    if (id === sequence) feedback(String(e), 'error');
    return;
  } finally {
    if (id === sequence) { loading = false; update(); }
  }
  if (id === sequence && canRepeat($('auto').checked, targets, selected)) await install(targets);
}
async function install(targets) {
  if ($('install').disabled) return;
  busy = true;
  drawDevices();
  const apk = file;
  feedback(m => m.installing(apk.name));
  const results = await Promise.all(targets.map(async serial => {
    try {
      const outcome = await call('install', { serial, path: apk.path });
      if (outcome === 'cancelled') {
        record(m => serial + '  ' + m.cancelled);
        return 'cancelled';
      }
      record(m => serial + '  ' + (outcome === 'reinstalled' ? m.reinstalled : m.installed), 'success');
      return 'success';
    } catch (e) {
      record(m => serial + '  ' + m.failure + e, 'error');
      return 'failed';
    }
  }));
  const failed = results.filter(r => r === 'failed').length;
  const cancelled = results.filter(r => r === 'cancelled').length;
  busy = false;
  if (failed || cancelled) {
    feedback(m => m.summary(failed, cancelled), failed ? 'error' : '');
  } else feedback(m => m.success(targets.length), 'success');
  drawDevices();
  if (pending) {
    const next = pending;
    pending = null;
    await applyFile(next);
  }
}
async function configure(reset) {
  try {
    const path = await call('configure_adb', { reset });
    if (!path) return;
    $('adb').textContent = reset ? t.builtIn : path;
    $('adb').title = path;
    $('reset').hidden = reset;
    $('auto').checked = false;
    adbHint = m => m.activeAdb + path;
    drawSettings();
    await refreshJob;
    await refresh();
  } catch (e) { adbHint = String(e); drawSettings(); }
}
$('custom').onclick = () => configure(false);
$('reset').onclick = () => configure(true);
$('log').onclick = () => panel('log');
$('settings').onclick = () => panel('settings');
$('back').onclick = () => panel();
document.onkeydown = e => { if (e.key === 'Escape') panel(); };
$('all').onclick = () => {
  const online = devices.filter(d => d.state === 'device').map(d => d.serial);
  selected = new Set(online.length === selected.size ? [] : online);
  feedback('');
  drawDevices();
};
$('refresh').onclick = async () => {
  $('refresh').classList.add('spin');
  await refresh();
  setTimeout(() => $('refresh').classList.remove('spin'), 550);
};
$('file').onclick = async () => openFile(await call('pick_apk'));
$('install').onclick = () => install([...selected]);
async function receive() { await openFile(await invoke('take_open'), true); }
async function start() {
  let stored;
  try { stored = localStorage.getItem('language'); } catch { /* Follow the system. */ }
  await setLanguage(stored);
  await listen('open-apk', receive);
  await receive();
  await listen('tauri://drag-enter', () => { $('drop').hidden = false; });
  await listen('tauri://drag-leave', () => { $('drop').hidden = true; });
  await listen('tauri://drag-drop', ({payload}) => {
    $('drop').hidden = true;
    openFile(payload.paths.find(p => /\.apk$/i.test(p)) || payload.paths[0]);
  });
  await refresh();
  setInterval(refresh, 2000);
}
start().catch(e => feedback(String(e), 'error'));
