export function reconcile(devices, selected, previous) {
  const online = devices.filter(d => d.state === 'device').map(d => d.serial);
  const kept = new Set(online.filter(id => selected.has(id)));
  // Never move a selection directly to a different handset on disconnect.
  if (!previous.some(d => d.state === 'device') && online.length === 1) kept.add(online[0]);
  return kept;
}

export function describe(path, bytes) {
  const split = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'));
  const size = bytes >= 1048576 ? `${(bytes / 1048576).toFixed(1)} MB` : `${Math.ceil(bytes / 1024)} KB`;
  return { name: path.slice(split + 1), folder: path.slice(0, split + 1), size };
}

export function canRepeat(auto, targets, selected) {
  return auto && targets.length > 0 && targets.every(id => selected.has(id));
}
