#!/usr/bin/env bun
/** Deterministic official Classic asset export. Requires Bun and no packages. */
import { copyFileSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { basename, extname, join, parse } from 'node:path';
import { parseArgs } from 'node:util';
import {
  alphaBounds,
  appendPreciseMasks,
  ATLAS_JSON_OPTIONS,
  COLLISION_BIT_ORDER,
  COLLISION_FILE,
  packAtlas,
  sameMetadata,
  unionBounds,
  verifyPreciseMasks,
  WHITE_PIXEL,
  type Asset,
  type Atlas,
  type AtlasFrame,
  type Frame,
  type Mask,
} from './lib/asset_atlas.ts';
import { integer, writeJsonArtifact } from './lib/common.ts';
import { listFiles, readJson, relativeResourcePath, sha256Bytes, sha256File } from './lib/files.ts';
import { encodePng, readPng, type RgbaImage } from './lib/png.ts';
import { parseXml, type XmlElement } from './lib/xml.ts';

type Audio = Record<string, { path: string; bytes: number; sha256: string }>;
type FileHashes = Record<string, string>;
type Manifest = { source_archives: FileHashes; source_files: FileHashes; generated_files: FileHashes };
type ImageFolder = 'Sprites' | 'Backgrounds';
type ReadBytes = (path: string) => Buffer;

const LICENSE_SOURCE = 'source/COPYING.txt';
const README_SOURCE = 'source/readme.txt';
const ATLAS_METADATA = 'atlas.json';
const ATLAS_IMAGE = 'atlas.png';
const AUDIO_METADATA = 'audio.json';
const MANIFEST = 'manifest.json';
const AUDIO_SOURCE = 'game/sound';

function replaceExtension(path: string, extension: string): string {
  return path.slice(0, -extname(path).length) + extension;
}

function requiredChild(xml: XmlElement, tag: string): XmlElement {
  const value = xml.children.find(node => node.tag === tag);
  if (!value) throw new Error(`Missing XML element: ${xml.tag}/${tag}`);
  return value;
}

function spriteMask(root: XmlElement): Mask {
  const mask = requiredChild(root, 'mask');
  const bounds = requiredChild(mask, 'bounds');
  return {
    shape: requiredChild(mask, 'shape').text!,
    separate: requiredChild(mask, 'separate').text === 'true',
    alpha_tolerance: integer(bounds.attrib.alphaTolerance ?? '0'),
    bounds_mode: bounds.attrib.mode!,
  };
}

function spriteOrigin(root: XmlElement): Asset['origin'] {
  const origin = requiredChild(root, 'origin');
  return [integer(origin.attrib.x), integer(origin.attrib.y)];
}

function spriteFramePaths(path: string): string[] {
  const frameNumber = (frame: string) => integer(parse(frame).name.trim().split(/\s+/).at(-1));
  return listFiles(replaceExtension(path, '.images'))
    .filter(frame => extname(frame) === '.png')
    .sort((left, right) => frameNumber(left) - frameNumber(right));
}

function* imageResources(source: string, folder: ImageFolder, recursive: boolean, read: ReadBytes = readFileSync) {
  for (const path of listFiles(join(source, folder), recursive)) {
    if (extname(path) !== '.xml' || basename(path).startsWith('_')) continue;
    const bytes = read(path);
    yield { path, name: parse(path).name, root: parseXml(bytes), bytes };
  }
}

function checkFileHashes(
  base: string,
  hashes: FileHashes,
  label: string,
  retainBytes?: (path: string) => boolean,
): ReadBytes {
  const verifiedBytes = new Map<string, Buffer>();
  for (const [path, expected] of Object.entries(hashes)) {
    const file = join(base, path);
    const bytes = readFileSync(file);
    if (sha256Bytes(bytes) !== expected) throw new Error(`${label} hash mismatch: ${path}`);
    if (retainBytes?.(file)) verifiedBytes.set(file, bytes);
  }
  return path => verifiedBytes.get(path) ?? readFileSync(path);
}

function verifyFrame(imagePath: string, image: RgbaImage, record: Frame, atlas: RgbaImage, mask?: Mask): void {
  if (image.width !== record.w || image.height !== record.h) throw new Error(`Frame dimension mismatch: ${imagePath}`);
  if (mask && !sameMetadata(record.bounds, alphaBounds(image, mask.alpha_tolerance))) {
    throw new Error(`Collision bounds mismatch: ${imagePath}`);
  }
  const rowBytes = image.width * 4;
  for (let row = 0; row < image.height; row++) {
    const target = ((record.y + row) * atlas.width + record.x) * 4;
    const start = row * rowBytes;
    if (!atlas.pixels.subarray(target, target + rowBytes).equals(image.pixels.subarray(start, start + rowBytes))) {
      throw new Error(`Atlas pixel mismatch: ${imagePath}, row ${row}`);
    }
  }
}

function verifyAtlas(source: string, output: string, readSource: ReadBytes, readOutput: ReadBytes) {
  const metadata = readJson<Atlas>(join(output, ATLAS_METADATA), readOutput);
  const atlasPath = join(output, ATLAS_IMAGE);
  const atlas = readPng(atlasPath, readOutput(atlasPath));
  if (atlas.width !== metadata.width || atlas.height !== metadata.height) throw new Error('Atlas dimension mismatch');
  if (!atlas.pixels.subarray(0, 4).equals(WHITE_PIXEL)) throw new Error('Missing white texel');
  if (metadata.collision_file !== COLLISION_FILE || metadata.collision_bit_order !== COLLISION_BIT_ORDER) {
    throw new Error('Unsupported or missing precise collision mask format');
  }
  const collision = readOutput(join(output, COLLISION_FILE));
  let collisionOffset = 0;
  let checked = 0;
  for (const folder of ['Sprites', 'Backgrounds'] as const) {
    const assets = folder === 'Sprites' ? metadata.sprites : metadata.backgrounds;
    for (const { path, name, root } of imageResources(source, folder, true, readSource)) {
      if (root.tag !== 'sprite' && root.tag !== 'background') continue;
      const asset = assets[name]!;
      if (asset.id !== integer(root.attrib.id)) throw new Error(`Resource ID mismatch: ${path}`);

      const paths = root.tag === 'sprite' ? spriteFramePaths(path) : [replaceExtension(path, '.png')];
      if (root.tag === 'sprite') {
        if (!sameMetadata(asset.origin, spriteOrigin(root))) throw new Error(`Sprite origin mismatch: ${path}`);
        if (!sameMetadata(asset.mask, spriteMask(root))) throw new Error(`Collision mask metadata mismatch: ${path}`);
      }
      if (paths.length !== asset.frames.length) throw new Error(`Frame count mismatch: ${path}`);
      const images = paths.map((imagePath, index) => {
        const image = readPng(imagePath, readSource(imagePath));
        verifyFrame(imagePath, image, asset.frames[index]!, atlas, root.tag === 'sprite' ? asset.mask : undefined);
        return image;
      });
      checked += images.length;
      if (root.tag === 'sprite') {
        if (!sameMetadata(asset.bounds, unionBounds(asset.frames.map(frame => frame.bounds!)))) {
          throw new Error(`Combined collision bounds mismatch: ${path}`);
        }
        collisionOffset = verifyPreciseMasks(asset, images, collision, collisionOffset);
      }
    }
  }
  if (collisionOffset !== collision.length) throw new Error('Trailing or missing precise collision bytes');
  return { images: checked, collisionBytes: collision.length };
}

function verifyAssets(source: string, original: string, output: string): void {
  const manifest = readJson<Manifest>(join(output, MANIFEST));
  const decodedOutputs = new Set([ATLAS_METADATA, ATLAS_IMAGE, COLLISION_FILE, AUDIO_METADATA].map(path => join(output, path)));
  const readOutput = checkFileHashes(output, manifest.generated_files, 'Generated file', path => decodedOutputs.has(path));
  const readSource = checkFileHashes(source, manifest.source_files, 'Source file', () => true);
  checkFileHashes(original, manifest.source_archives, 'Official archive');
  const atlas = verifyAtlas(source, output, readSource, readOutput);
  const { sounds } = readJson<{ sounds: Audio }>(join(output, AUDIO_METADATA), readOutput);
  for (const record of Object.values(sounds)) {
    const generatedDigest = Object.hasOwn(manifest.generated_files, record.path)
      ? manifest.generated_files[record.path]!
      : sha256File(join(output, record.path));
    if (generatedDigest !== sha256File(join(original, AUDIO_SOURCE, basename(record.path)))) {
      throw new Error(`Audio mismatch: ${record.path}`);
    }
  }
  console.log(`Verified ${atlas.images} images pixel-for-pixel, origins/IDs, ${atlas.collisionBytes} precise collision bytes, ${Object.keys(sounds).length} sounds, and all SHA-256 hashes`);
}

function collectAtlasSources(source: string) {
  const frames: AtlasFrame[] = [];
  const sprites: Record<string, Asset> = {};
  const backgrounds: Record<string, Asset> = {};
  const sourceHashes: FileHashes = {};
  const collision: Buffer[] = [];
  let collisionOffset = 0;
  const readFrame = (path: string) => {
    const bytes = readFileSync(path);
    const image = readPng(path, bytes);
    sourceHashes[relativeResourcePath(source, path)] = sha256Bytes(bytes);
    return image;
  };
  for (const { path, name, root, bytes } of imageResources(source, 'Sprites', true)) {
    if (root.tag !== 'sprite') continue;
    const origin = spriteOrigin(root);
    const paths = spriteFramePaths(path);
    if (!paths.length) throw new Error(`Sprite has no frames: ${path}`);
    if (Object.hasOwn(sprites, name)) throw new Error(`Duplicate sprite name: ${name}`);
    const id = integer(root.attrib.id);
    const mask = spriteMask(root);
    if (mask.bounds_mode !== 'AUTO') throw new Error(`Unsupported source mask bounds mode: ${path}`);
    const asset: Asset = { id, origin, frames: [], mask };
    sprites[name] = asset;
    sourceHashes[relativeResourcePath(source, path)] = sha256Bytes(bytes);
    const images = paths.map((imagePath, index) => {
      const image = readFrame(imagePath);
      const bounds = alphaBounds(image, mask.alpha_tolerance);
      const record = { x: 0, y: 0, w: image.width, h: image.height, bounds };
      asset.frames.push(record);
      frames.push({ name: `sprite:${name}:${String(index).padStart(5, '0')}`, record, pixels: image.pixels });
      return image;
    });
    asset.bounds = unionBounds(asset.frames.map(frame => frame.bounds!));
    collisionOffset = appendPreciseMasks(asset, images, collision, collisionOffset);
  }

  for (const { path, name, root, bytes } of imageResources(source, 'Backgrounds', false)) {
    const image = readFrame(replaceExtension(path, '.png'));
    const record = { x: 0, y: 0, w: image.width, h: image.height };
    backgrounds[name] = {
      id: integer(root.attrib.id),
      origin: [0, 0],
      frames: [record],
      use_as_tileset: root.findText('useAsTileset') === 'true',
    };
    frames.push({ name: `background:${name}`, record, pixels: image.pixels });
    sourceHashes[relativeResourcePath(source, path)] = sha256Bytes(bytes);
  }
  return { frames, sprites, backgrounds, sourceHashes, collision: Buffer.concat(collision, collisionOffset) };
}

function copyAudio(original: string, output: string): Audio {
  const soundDir = join(original, AUDIO_SOURCE);
  if (!statSync(soundDir).isDirectory()) throw new Error(`Missing official audio directory: ${soundDir}`);
  mkdirSync(join(output, 'audio'), { recursive: true });
  const audio: Audio = {};
  for (const path of listFiles(soundDir)) {
    const name = `audio/${basename(path)}`;
    copyFileSync(path, join(output, name));
    audio[parse(path).name] = { path: name, bytes: statSync(path).size, sha256: sha256File(path) };
  }
  return audio;
}

function exportAssets(source: string, original: string, output: string, atlasWidth: number): void {
  const { frames, sprites, backgrounds, sourceHashes, collision } = collectAtlasSources(source);
  const atlas = packAtlas(frames, atlasWidth);
  mkdirSync(output, { recursive: true });
  writeFileSync(join(output, ATLAS_IMAGE), encodePng(atlas));
  writeFileSync(join(output, COLLISION_FILE), collision);
  const metadata: Atlas = {
    version: 1,
    width: atlas.width,
    height: atlas.height,
    white_pixel: [0, 0],
    collision_file: COLLISION_FILE,
    collision_bit_order: COLLISION_BIT_ORDER,
    sprites,
    backgrounds,
  };
  writeJsonArtifact(join(output, ATLAS_METADATA), metadata, false, ATLAS_JSON_OPTIONS);

  const audio = copyAudio(original, output);
  writeJsonArtifact(join(output, AUDIO_METADATA), { version: 1, sounds: audio }, false, ATLAS_JSON_OPTIONS);
  copyFileSync(join(original, LICENSE_SOURCE), join(output, 'LICENSE'));
  copyFileSync(join(original, README_SOURCE), join(output, 'ORIGINAL_README.txt'));

  const archives = Object.fromEntries(listFiles(original)
    .filter(path => extname(path) === '.zip')
    .map(path => [basename(path), sha256File(path)]));
  const generatedPaths = [ATLAS_IMAGE, ATLAS_METADATA, COLLISION_FILE, AUDIO_METADATA, 'LICENSE', 'ORIGINAL_README.txt',
    ...Object.values(audio).map(record => record.path)].sort();
  const spriteAssets = Object.values(sprites);
  const counts = {
    sprites: spriteAssets.length,
    sprite_frames: spriteAssets.reduce((count, sprite) => count + sprite.frames.length, 0),
    backgrounds: Object.keys(backgrounds).length,
    audio: Object.keys(audio).length,
    collision_bytes: collision.length,
    precise_masks: spriteAssets.filter(sprite => sprite.mask!.shape === 'PRECISE')
      .reduce((count, sprite) => count + (sprite.mask!.separate ? sprite.frames.length : 1), 0),
  };
  const manifest = {
    version: 1,
    source_archives: archives,
    source_files: sourceHashes,
    generated_files: Object.fromEntries(generatedPaths.map(name => [name, sha256File(join(output, name))])),
    counts,
  };
  writeJsonArtifact(join(output, MANIFEST), manifest, false, ATLAS_JSON_OPTIONS);
  console.log(`Exported ${counts.sprites} sprites, ${frames.length} images, ${counts.collision_bytes} precise collision bytes, ${counts.audio} sounds; atlas ${atlas.width}x${atlas.height}`);
}

function main(): void {
  const { values } = parseArgs({
    options: {
      source: { type: 'string', default: 'references/classic-1.1' },
      original: { type: 'string', default: 'references/original' },
      output: { type: 'string', default: 'assets' },
      'atlas-width': { type: 'string', default: '2048' },
      verify: { type: 'boolean', default: false },
      help: { type: 'boolean', short: 'h' },
    },
  });
  if (values.help) {
    console.log('Usage: bun tools/export_assets.ts [--source PATH] [--original PATH] [--output PATH] [--atlas-width 2048] [--verify]\nExport official Classic assets deterministically, or verify all existing pixels, collision bits and hashes without writing.');
    return;
  }
  const width = integer(values['atlas-width']);
  if (width < 2 || !Number.isInteger(Math.log2(width))) throw new Error('--atlas-width must be a power of two greater than one');
  if (values.verify) verifyAssets(values.source, values.original, values.output);
  else exportAssets(values.source, values.original, values.output, width);
}

if (import.meta.main) {
  try {
    main();
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error));
    process.exitCode = 1;
  }
}
