export function setStatus(message, kind) {
  const status = document.getElementById('status');
  if (!status) return;
  status.hidden = !kind;
  if (kind) {
    status.textContent = message;
    status.className = kind;
  } else {
    status.removeAttribute('class');
  }
}

function fullscreenMessage(message = '') {
  const status = document.getElementById('fullscreen-status');
  if (!status) return;
  status.hidden = !message;
  status.textContent = message;
  if (!message) status.removeAttribute('class');
}

export function fullscreenActive() {
  return Boolean(document.fullscreenElement || document.webkitFullscreenElement);
}

export async function toggleFullscreen() {
  const root = document.documentElement;
  try {
    if (fullscreenActive()) {
      await [document.exitFullscreen, document.webkitExitFullscreen]
        .find(method => typeof method === "function").call(document);
    } else {
      if (!root) return;
      const request = [root.requestFullscreen, root.webkitRequestFullscreen, root.webkitRequestFullScreen]
        .find(method => typeof method === "function");
      await request.call(root);
    }
  } catch {
    fullscreenMessage("Could not change fullscreen. Use your browser's fullscreen controls.");
  } finally {
    if (document.hasFocus()) document.getElementById('spelunky-canvas')?.focus();
  }
}

export function publishPause(open) {
  window.__spelunkyPauseMenuOpen = open;
  window.dispatchEvent(new Event('spelunky-pause-menu-state'));
}

function observe(events, listener) {
  const unsubscribe = () => {
    for (const [target, type] of events) target.removeEventListener(type, listener);
  };
  try {
    for (const [target, type] of events) target.addEventListener(type, listener);
  } catch (error) {
    unsubscribe();
    throw error;
  }
  return unsubscribe;
}

export function observeFocus(canvas, focus) {
  const events = [[window, 'focus'], [window, 'blur'], [canvas, 'focus'], [canvas, 'blur']];
  return observe(events, event => {
    focus(event.type === 'focus' && document.hasFocus() && document.activeElement === canvas);
  });
}

export function observeFullscreen(fullscreen) {
  const events = [[document, 'fullscreenchange'], [document, 'webkitfullscreenchange']];
  return observe(events, () => {
    fullscreenMessage();
    fullscreen(fullscreenActive());
  });
}

export function chooseFiles(accept, folder) {
  return new Promise((resolve, reject) => {
    const input = document.createElement('input');
    input.type = 'file';
    input.accept = accept;
    input.multiple = folder;
    input.webkitdirectory = folder;
    const finish = () => {
      input.onchange = null;
      input.removeEventListener('cancel', finish);
      if (input.files?.length) resolve(input.files);
      else reject(folder ? 'No folder selected' : 'No file selected');
    };
    input.onchange = finish;
    input.addEventListener('cancel', finish);
    input.click();
  });
}

export function downloadFile(name, bytes, type) {
  const anchor = document.createElement('a');
  const url = URL.createObjectURL(new Blob([bytes], { type }));
  try {
    anchor.href = url;
    anchor.download = name;
    document.body.appendChild(anchor);
    anchor.click();
  } finally {
    anchor.remove();
    // Firefox consumes the object URL in a later task.
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }
}
