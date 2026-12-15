import { afterEach, expect, test } from 'bun:test';
import { observeFocus } from '../../crates/app/src/browser.js';
import { stream } from '../../crates/app/src/audio/web/voice.js';

const originals = new Map();

function installGlobal(name, value) {
  originals.set(name, Object.getOwnPropertyDescriptor(globalThis, name));
  Object.defineProperty(globalThis, name, { configurable: true, value });
}

afterEach(() => {
  for (const [name, descriptor] of originals) {
    if (descriptor) Object.defineProperty(globalThis, name, descriptor);
    else delete globalThis[name];
  }
  originals.clear();
});

test('partial focus registration detaches every installed listener', () => {
  class Canvas extends EventTarget {
    addEventListener(type, callback) {
      if (type === 'blur') throw new Error('unsupported blur');
      super.addEventListener(type, callback);
    }
  }
  const canvas = new Canvas();
  installGlobal('window', new EventTarget());
  installGlobal('document', { hasFocus: () => true, activeElement: canvas });
  const changes = [];
  expect(() => observeFocus(canvas, focused => changes.push(focused))).toThrow('unsupported blur');
  window.dispatchEvent(new Event('blur'));
  canvas.dispatchEvent(new Event('focus'));
  expect(changes).toEqual([]);
});

function controlledStream() {
  const attempts = [];
  const loads = [];
  installGlobal('Audio', class {
    ended = false;
    play() {
      const attempt = Promise.withResolvers();
      attempts.push({ ...attempt, preload: this.preload });
      return attempt.promise;
    }
    load() { loads.push(this.src); }
    pause() {}
    removeAttribute(name) { delete this[name]; }
  });
  const connected = new Set();
  const node = () => ({
    context, gain: {}, pan: {},
    connect() { connected.add(this); },
    disconnect() { connected.delete(this); },
  });
  const context = { createMediaElementSource: node, createGain: node, createStereoPanner: node };
  const voice = stream(context, 'blob:song', true, 1);
  return { voice, attempts, loads, connected };
}

test('streams request no preload and clear their source when autoplay is blocked', async () => {
  const { voice, attempts, loads, connected } = controlledStream();
  voice.start(0.4, 0.2);
  expect(attempts[0].preload).toBe('none');
  expect(loads).toEqual([]);
  attempts[0].reject(new DOMException('Blocked autoplay', 'NotAllowedError'));
  await Promise.resolve();
  expect(voice.rejected()).toBe(true);
  expect(voice.isFinished(0)).toBe(true);
  voice.stop();
  expect(loads).toEqual([undefined]);
  expect(connected.size).toBe(0);
});

test('paused and stopped streams ignore earlier play promises', async () => {
  const { voice, attempts, connected } = controlledStream();
  voice.start(0.4, 0.2);
  expect(connected.size).toBe(3);
  voice.pause();
  voice.resume();
  attempts[0].reject(new Error('superseded'));
  await Promise.resolve();
  expect(voice.rejected()).toBe(false);
  expect(voice.isFinished(0)).toBe(false);
  voice.stop();
  attempts[1].resolve();
  await Promise.resolve();
  expect(voice.isFinished(0)).toBe(true);
  expect(connected.size).toBe(0);
});
