import { reconcile, describe, canRepeat } from './model.js';
const { core: { invoke }, event: { listen } } = window.__TAURI__;
const $ = id => document.getElementById(id);
const states = { device: '在线', offline: '离线', unauthorized: '待授权', recovery: '恢复模式', bootloader: '引导模式' };
let devices = [], selected = new Set(), file = null, pending = null;
let busy = false, loading = false, refreshJob, adbError = '', sequence = 0;
let result = '', tone = '';

function record(text, kind = '') {
  const item = document.createElement('li');
  item.textContent = `${new Date().toLocaleTimeString()}  ${text}`;
  item.className = kind;
  $('history').prepend(item);
  if ($('history').childElementCount > 150) $('history').lastChild.remove();
}
function feedback(text, kind = '') {
  result = text;
  tone = kind;
  if (text) record(text, kind);
  update();
}
function update() {
  const online = devices.filter(d => d.state === 'device').length;
  $('count').textContent = devices.length ? `连接设备 · ${devices.length}` : '连接设备';
  $('all').hidden = online < 2;
  $('all').textContent = online === selected.size ? '取消全选' : '全选';
  $('all').disabled = $('settings').disabled = busy;
  $('install').disabled = busy || loading || !file || !selected.size || !!adbError;
  $('install').textContent = busy ? '安装中…' : selected.size > 1 ? `安装到 ${selected.size} 台` : '安装';
  const hint = !file ? '等待选择安装包' : !online ? '请连接并授权设备' : !selected.size ? '请选择设备' : `已选 ${selected.size} 台设备`;
  $('status').textContent = adbError ? 'ADB 异常，点击查看' : result || hint;
  $('status').className = adbError ? 'error' : tone;
}
function drawDevices() {
  const list = $('devices');
  const scroll = list.scrollTop;
  list.replaceChildren();
  if (!devices.length) {
    const empty = document.createElement('div');
    empty.className = 'empty';
    empty.textContent = adbError ? '请在右上角设置中检查 ADB 路径' : '请连接 Android 设备并开启 USB 调试';
    list.append(empty);
  }
  for (const { serial, model, state } of devices) {
    const row = document.createElement('label');
    row.title = `${model}  ${serial}  ${state}`;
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
    for (const [key, text] of [['model', model || serial], ['serial', model ? serial : ''], ['state', states[state] || state]]) {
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
    try { next = await invoke('devices'); } catch (e) { error = String(e); }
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
  $('heading').textContent = mode === 'settings' ? '安装设置' : '安装日志';
  if (mode === 'log' && !$('history').childElementCount) record('暂无安装记录');
}
async function openFile(path, external = false) {
  if (!path) return;
  panel();
  const request = { path, targets: external && file && $('auto').checked ? [...selected] : [] };
  if (busy) {
    pending = request;
    feedback('当前安装完成后打开新文件');
  } else await applyFile(request);
}
async function applyFile({ path, targets }) {
  const id = ++sequence;
  loading = true;
  update();
  try {
    const size = await invoke('apk_size', { path });
    if (id !== sequence) return;
    file = { path, ...describe(path, size) };
    $('name').textContent = file.name;
    $('path').textContent = `${file.size} · ${file.folder}`;
    $('file').title = path;
    $('choose').textContent = '更换';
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
  feedback(`正在安装 ${apk.name}，请留意手机提示`);
  const results = await Promise.all(targets.map(async serial => {
    try {
      const outcome = await invoke('install', { serial, path: apk.path });
      if (outcome === 'cancelled') {
        record(`${serial}  已取消重装，保留原应用`);
        return 'cancelled';
      }
      record(`${serial}  ${outcome === 'reinstalled' ? '卸载并重新安装完成' : '安装完成'}`, 'success');
      return 'success';
    } catch (e) {
      record(`${serial}  安装失败：${e}`, 'error');
      return 'failed';
    }
  }));
  const failed = results.filter(r => r === 'failed').length;
  const cancelled = results.filter(r => r === 'cancelled').length;
  busy = false;
  if (failed || cancelled) {
    const summary = [failed && `${failed} 台失败`, cancelled && `${cancelled} 台取消`].filter(Boolean).join('，');
    feedback(`${summary}，点击查看日志`, failed ? 'error' : '');
  } else feedback(`${targets.length} 台设备安装完成`, 'success');
  drawDevices();
  if (pending) {
    const next = pending;
    pending = null;
    await applyFile(next);
  }
}
async function configure(reset) {
  try {
    const path = await invoke('configure_adb', { reset });
    if (!path) return;
    $('adb').textContent = reset ? '内置 ADB' : path;
    $('adb').title = path;
    $('reset').hidden = reset;
    $('auto').checked = false;
    $('hint').textContent = '本次运行使用：' + path;
    await refreshJob;
    await refresh();
  } catch (e) { $('hint').textContent = String(e); }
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
$('file').onclick = async () => openFile(await invoke('pick_apk'));
$('install').onclick = () => install([...selected]);
async function receive() { await openFile(await invoke('take_open'), true); }
async function start() {
  drawDevices();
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
