import type { RgbaImage } from './png.ts';

export type Bounds = [left: number, top: number, right: number, bottom: number] | null;

interface PreciseMask {
  mask_offset: number;
  mask_stride: number;
  mask_width: number;
  mask_height: number;
  mask_bounds: Bounds;
}

export interface Frame extends Partial<PreciseMask> {
  x: number;
  y: number;
  w: number;
  h: number;
  bounds?: Bounds;
}

export type Mask = { shape: string; separate: boolean; alpha_tolerance: number; bounds_mode: string };
export type Asset = { id: number; origin: [number, number]; frames: Frame[]; mask?: Mask; bounds?: Bounds; use_as_tileset?: boolean };
export type Atlas = { version: number; width: number; height: number; white_pixel: number[];
  collision_file: string; collision_bit_order: string; sprites: Record<string, Asset>; backgrounds: Record<string, Asset> };
export type AtlasFrame = {
  name: string;
  record: Frame;
  pixels: Buffer;
};

export const COLLISION_FILE = 'collision.bin';
export const COLLISION_BIT_ORDER = 'lsb0';
export const WHITE_PIXEL = Buffer.from([255, 255, 255, 255]);

// The atlas exporter uses code unit ordering for file and resource names.
export function compareNames(left: string, right: string): number {
  return left < right ? -1 : left > right ? 1 : 0;
}

export const ATLAS_JSON_OPTIONS = { sortKeys: compareNames };

/** Compare parsed atlas metadata, including absent optional fields. */
export function sameMetadata(left: unknown, right: unknown): boolean {
  if (left === right || (Number.isNaN(left) && Number.isNaN(right))) return true;
  if (left === null || right === null || typeof left !== 'object' || typeof right !== 'object') return false;
  if (Array.isArray(left)) {
    return Array.isArray(right)
      && left.length === right.length
      && left.every((value, index) => sameMetadata(value, right[index]));
  }
  if (Array.isArray(right)) return false;

  const fields = Object.entries(left);
  const other = right as Record<string, unknown>;
  return fields.length === Object.keys(other).length
    && fields.every(([key, value]) => Object.hasOwn(other, key) && sameMetadata(value, other[key]));
}

export function packAtlas(frames: AtlasFrame[], width: number): RgbaImage {
  const ordered = [...frames].sort((left, right) =>
    right.record.h - left.record.h || right.record.w - left.record.w || compareNames(left.name, right.name));
  let shelfX = 0;
  let shelfY = 2;
  let shelfHeight = 0;
  for (const { name, record } of ordered) {
    const paddedWidth = record.w + 2;
    if (paddedWidth > width) throw new Error(`Frame too wide for atlas: ${name}`);
    if (shelfX + paddedWidth > width) {
      shelfX = 0;
      shelfY += shelfHeight;
      shelfHeight = 0;
    }
    record.x = shelfX + 1;
    record.y = shelfY + 1;
    shelfX += paddedWidth;
    shelfHeight = Math.max(shelfHeight, record.h + 2);
  }

  const height = 2 ** Math.ceil(Math.log2(shelfY + shelfHeight));
  const pixels = Buffer.alloc(width * height * 4);
  WHITE_PIXEL.copy(pixels);
  for (const { record, pixels: framePixels } of frames) {
    for (let row = 0; row < record.h; row++) {
      const target = ((record.y + row) * width + record.x) * 4;
      const rowBytes = record.w * 4;
      framePixels.copy(pixels, target, row * rowBytes, (row + 1) * rowBytes);
    }
  }
  return { width, height, pixels };
}

function alphaAt({ width, pixels }: RgbaImage, x: number, y: number): number {
  return pixels[(y * width + x) * 4 + 3]!;
}

export function alphaBounds(image: RgbaImage, tolerance = 0): Bounds {
  const { width, height } = image;
  let left = width, top = height, right = -1, bottom = -1;
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      if (alphaAt(image, x, y) > tolerance) {
        left = Math.min(left, x);
        top = Math.min(top, y);
        right = Math.max(right, x);
        bottom = Math.max(bottom, y);
      }
    }
  }
  return right < 0 ? null : [left, top, right, bottom];
}
export function unionBounds(values: Bounds[]): Bounds {
  const bounds = values.filter((value): value is NonNullable<Bounds> => value !== null);
  return bounds.length ? [Math.min(...bounds.map(b => b[0])), Math.min(...bounds.map(b => b[1])),
    Math.max(...bounds.map(b => b[2])), Math.max(...bounds.map(b => b[3]))] : null;
}
function encodePreciseMask(images: RgbaImage[], bounds: Bounds, tolerance: number, offset: number) {
  const width = Math.max(...images.map(image => image.width));
  const height = Math.max(...images.map(image => image.height));
  const stride = Math.ceil(width / 8);
  const bytes = Buffer.alloc(stride * height);
  for (const image of images) {
    for (let y = 0; y < image.height; y++) {
      for (let x = 0; x < image.width; x++) {
        if (alphaAt(image, x, y) > tolerance) {
          bytes[y * stride + Math.floor(x / 8)]! |= 1 << (x % 8);
        }
      }
    }
  }
  const metadata: PreciseMask = {
    mask_offset: offset,
    mask_stride: stride,
    mask_width: width,
    mask_height: height,
    mask_bounds: bounds,
  };
  return { metadata, segment: { bytes, end: offset + bytes.length } };
}

function* preciseFrameMasks(asset: Asset, images: RgbaImage[], offset: number) {
  const mask = asset.mask!;
  let sharedMetadata: PreciseMask | undefined;
  for (const [index, frame] of asset.frames.entries()) {
    if (sharedMetadata) {
      yield { index, frame, metadata: sharedMetadata, segment: undefined };
      continue;
    }
    const group = mask.separate ? [images[index]!] : images;
    const bounds = mask.separate ? frame.bounds! : asset.bounds!;
    const { metadata, segment } = encodePreciseMask(group, bounds, mask.alpha_tolerance, offset);
    if (!mask.separate) sharedMetadata = metadata;
    yield { index, frame, metadata, segment };
    offset = segment.end;
  }
}

export function appendPreciseMasks(asset: Asset, images: RgbaImage[], collision: Buffer[], offset: number): number {
  if (asset.mask!.shape !== 'PRECISE') return offset;
  for (const { frame, metadata, segment } of preciseFrameMasks(asset, images, offset)) {
    Object.assign(frame, metadata);
    if (segment) {
      collision.push(segment.bytes);
      offset = segment.end;
    }
  }
  return offset;
}

export function verifyPreciseMasks(asset: Asset, images: RgbaImage[], collision: Buffer, expectedOffset: number): number {
  const fields = ['mask_offset', 'mask_stride', 'mask_width', 'mask_height', 'mask_bounds'] as const;
  const mask = asset.mask!;
  if (mask.shape !== 'PRECISE') {
    if (asset.frames.some(frame => fields.some(key => Object.hasOwn(frame, key)))) throw new Error('Non-precise frame unexpectedly has a bitmask');
    return expectedOffset;
  }
  for (const { index, frame, metadata: expected, segment } of preciseFrameMasks(asset, images, expectedOffset)) {
    if (fields.some(key => !Object.hasOwn(frame, key) || !sameMetadata(frame[key], expected[key])))
      throw new Error(`Precise mask metadata mismatch: resource ${asset.id}, frame ${index}`);
    if (!segment) continue;
    const { mask_offset: offset, mask_stride: stride } = expected;
    const { bytes, end } = segment;
    if (offset < 0 || end > collision.length)
      throw new Error(`Precise mask outside collision.bin: resource ${asset.id}, frame ${index}`);
    const actual = collision.subarray(offset, end);
    if (!bytes.equals(actual)) {
      const byte = bytes.findIndex((value, position) => value !== actual[position]);
      const row = Math.floor(byte / stride);
      throw new Error(`Precise mask bit mismatch: resource ${asset.id}, frame ${index}, row ${row}, byte ${byte % stride}`);
    }
    expectedOffset = end;
  }
  return expectedOffset;
}
