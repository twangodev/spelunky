/// <reference types="vite/client" />

interface Window {
  __spelunkyPauseMenuOpen?: unknown;
}

declare module 'virtual:spelunky' {
  export default function init(): Promise<unknown>;
  export function start(): void | Promise<void>;
}
