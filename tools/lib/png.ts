import { readFileSync } from 'node:fs';
import { deflateSync, inflateSync } from 'node:zlib';
import { crc32 } from './crc32.ts';

export interface RgbaImage {
  width: number;
  height: number;
  pixels: Buffer;
}

const PNG_SIGNATURE = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);

function paethPredictor(left: number, above: number, upperLeft: number): number {
  const estimate = left + above - upperLeft;
  const leftDistance = Math.abs(estimate - left);
  const aboveDistance = Math.abs(estimate - above);
  const diagonalDistance = Math.abs(estimate - upperLeft);
  if (leftDistance <= aboveDistance && leftDistance <= diagonalDistance) return left;
  return aboveDistance <= diagonalDistance ? above : upperLeft;
}

export function readPng(path: string): RgbaImage {
  const data = readFileSync(path);
  if (!data.subarray(0, 8).equals(PNG_SIGNATURE)) throw new Error(`Not a PNG: ${path}`);
  let offset = PNG_SIGNATURE.length;
  let width = 0;
  let height = 0;
  let channels = 0;
  const compressed: Buffer[] = [];
  while (offset < data.length) {
    if (offset + 12 > data.length) throw new Error(`Truncated PNG: ${path}`);
    const length = data.readUInt32BE(offset);
    if (offset + 12 + length > data.length) throw new Error(`Truncated PNG chunk: ${path}`);
    const kind = data.subarray(offset + 4, offset + 8);
    const payload = data.subarray(offset + 8, offset + 8 + length);
    if (crc32(Buffer.concat([kind, payload])) !== data.readUInt32BE(offset + 8 + length))
      throw new Error(`Invalid PNG CRC: ${path}`);
    const type = kind.toString('ascii');
    if (type === 'IHDR') {
      if (length !== 13) throw new Error(`Invalid PNG header: ${path}`);
      width = payload.readUInt32BE(0);
      height = payload.readUInt32BE(4);
      if (payload[8] !== 8 || ![2, 6].includes(payload[9]!) || payload[10] || payload[11] || payload[12])
        throw new Error(`Unsupported PNG encoding: ${path}`);
      channels = payload[9] === 6 ? 4 : 3;
    } else if (type === 'IDAT') compressed.push(payload);
    else if (type === 'IEND') break;
    offset += 12 + length;
  }
  if (!channels) throw new Error(`Missing PNG header: ${path}`);
  const stride = width * channels;
  const raw = inflateSync(Buffer.concat(compressed));
  if (raw.length !== (stride + 1) * height) throw new Error(`Invalid PNG pixel length: ${path}`);
  const pixels = Buffer.alloc(width * height * 4);
  let previous = Buffer.alloc(stride);
  for (let y = 0; y < height; y++) {
    const start = y * (stride + 1);
    const filter = raw[start]!;
    if (filter > 4) throw new Error(`Invalid PNG filter ${filter}: ${path}`);
    const row = Buffer.from(raw.subarray(start + 1, start + 1 + stride));
    for (let x = 0; x < stride; x++) {
      const left = x >= channels ? row[x - channels]! : 0;
      const above = previous[x]!;
      const upperLeft = x >= channels ? previous[x - channels]! : 0;
      let predictor = 0;
      if (filter === 1) predictor = left;
      else if (filter === 2) predictor = above;
      else if (filter === 3) predictor = Math.floor((left + above) / 2);
      else if (filter === 4) predictor = paethPredictor(left, above, upperLeft);
      row[x] = (row[x]! + predictor) & 255;
    }
    if (channels === 4) {
      row.copy(pixels, y * width * 4);
    } else {
      for (let x = 0; x < width; x++) {
        const pixelOffset = (y * width + x) * 4;
        row.copy(pixels, pixelOffset, x * 3, x * 3 + 3);
        pixels[pixelOffset + 3] = 255;
      }
    }
    previous = row;
  }
  return { width, height, pixels };
}

export function encodePng({ width, height, pixels }: RgbaImage): Buffer {
  function encodeChunk(kind: string, payload: Buffer): Buffer {
    const type = Buffer.from(kind);
    const length = Buffer.alloc(4);
    const crc = Buffer.alloc(4);
    length.writeUInt32BE(payload.length);
    crc.writeUInt32BE(crc32(Buffer.concat([type, payload])));
    return Buffer.concat([length, type, payload, crc]);
  }
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header[8] = 8;
  header[9] = 6;
  const stride = width * 4;
  const rows = Buffer.alloc((stride + 1) * height);
  for (let y = 0; y < height; y++) {
    pixels.copy(rows, y * (stride + 1) + 1, y * stride, (y + 1) * stride);
  }
  return Buffer.concat([
    PNG_SIGNATURE,
    encodeChunk('IHDR', header),
    encodeChunk('IDAT', deflateSync(rows, { level: 9 })),
    encodeChunk('IEND', Buffer.alloc(0)),
  ]);
}
