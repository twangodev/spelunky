import { expect, test } from 'bun:test';
import { crc32, deflateSync } from 'node:zlib';
import { encodePng, readPng } from './png.ts';

// One RGB pixel with a matching transparency key. Classic reads the stored RGB
// samples as opaque and still validates metadata it doesn't use.
function rgbFixture(scanline: number[], corruptText = false): Buffer {
  function chunk(name: string, payload: Buffer): Buffer {
    const body = Buffer.concat([Buffer.from(name), payload]);
    const bytes = Buffer.alloc(body.length + 8);
    bytes.writeUInt32BE(payload.length);
    body.copy(bytes, 4);
    bytes.writeUInt32BE(crc32(body), 4 + body.length);
    if (name === 'tEXt' && corruptText) bytes[bytes.length - 1] ^= 1;
    return bytes;
  }
  return Buffer.concat([
    Buffer.from('89504e470d0a1a0a', 'hex'),
    chunk('IHDR', Buffer.from('00000001000000010802000000', 'hex')),
    chunk('tRNS', Buffer.from([0, 1, 0, 2, 0, 3])),
    chunk('tEXt', Buffer.from('title\0fixture')),
    chunk('IDAT', deflateSync(Buffer.from(scanline))),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

test('keeps an RGB color key opaque and preserves RGBA samples through export', () => {
  const rgb = readPng('rgb.png', rgbFixture([0, 1, 2, 3]));
  expect(rgb).toEqual({ width: 1, height: 1, pixels: Buffer.from([1, 2, 3, 255]) });
  const rgba = { width: 2, height: 1, pixels: Buffer.from([1, 2, 3, 0, 4, 5, 6, 127]) };
  expect(readPng('rgba.png', encodePng(rgba))).toEqual(rgba);
});

test('rejects corrupt ancillary chunks and scanlines longer than the image declares', () => {
  expect(() => readPng('checksum.png', rgbFixture([0, 1, 2, 3], true))).toThrow(/checksum\.png.*CRC/);
  expect(() => readPng('surplus.png', rgbFixture([0, 1, 2, 3, 4]))).toThrow('surplus.png');
});
