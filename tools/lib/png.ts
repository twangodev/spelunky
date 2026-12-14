import { readFileSync } from 'node:fs';
import { crc32, inflateSync } from 'node:zlib';
import { PNG } from 'pngjs';

export interface RgbaImage {
  width: number;
  height: number;
  pixels: Buffer;
}

const PNG_SIGNATURE = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);

// Classic uses stored RGB/RGBA samples for its collision masks, ignoring ancillary
// metadata such as tRNS. The asset verifier still checks every chunk's checksum.
function validatedClassicPng(data: Buffer): Buffer {
  if (!data.subarray(0, 8).equals(PNG_SIGNATURE)) throw new Error('Invalid PNG signature');
  const chunks: Buffer[] = [PNG_SIGNATURE];
  const compressed: Buffer[] = [];
  let expectedScanlineBytes = 0;
  for (let start = 8; start < data.length;) {
    if (start + 12 > data.length) throw new Error('Truncated PNG chunk');
    const length = data.readUInt32BE(start);
    const payloadStart = start + 8;
    const end = payloadStart + length;
    if (end + 4 > data.length) throw new Error('Truncated PNG chunk');
    if (crc32(data.subarray(start + 4, end)) !== data.readUInt32BE(end)) throw new Error('Invalid PNG CRC');
    const type = data.toString('ascii', start + 4, payloadStart);
    const payload = data.subarray(payloadStart, end);
    if (type === 'IHDR') {
      if (length !== 13) throw new Error('Invalid PNG header');
      const colorType = payload[9];
      if (payload[8] !== 8 || (colorType !== 2 && colorType !== 6) || payload[12] !== 0) {
        throw new Error('Unsupported PNG encoding');
      }
      const width = payload.readUInt32BE(0);
      const height = payload.readUInt32BE(4);
      expectedScanlineBytes = (1 + width * (colorType === 6 ? 4 : 3)) * height;
    } else if (type === 'IDAT') {
      compressed.push(payload);
    }
    if (type === 'IHDR' || type === 'IDAT' || type === 'IEND') chunks.push(data.subarray(start, end + 4));
    if (type === 'IEND') break;
    start = end + 4;
  }
  // pngjs caps its inflate at the last expected row, hiding surplus pixel data.
  if (!expectedScanlineBytes) throw new Error('Missing PNG image dimensions');
  const scanlines = inflateSync(Buffer.concat(compressed), { maxOutputLength: expectedScanlineBytes });
  if (scanlines.length !== expectedScanlineBytes) throw new Error('Invalid PNG pixel length');
  return Buffer.concat(chunks);
}

export function readPng(path: string, data = readFileSync(path)): RgbaImage {
  try {
    const { width, height, data: pixels } = PNG.sync.read(validatedClassicPng(data), { checkCRC: false });
    return { width, height, pixels };
  } catch (cause) {
    throw new Error(`Cannot read PNG ${path}: ${cause instanceof Error ? cause.message : cause}`, { cause });
  }
}

export function encodePng({ width, height, pixels }: RgbaImage): Buffer {
  return PNG.sync.write({ width, height, data: pixels }, { filterType: 0, deflateLevel: 9, deflateStrategy: 0 });
}
