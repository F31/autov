#!/usr/bin/env node
// Writes the small synthetic GLink content fixtures and their manifest.
// All bytes are generated locally; nothing is downloaded.

import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const fixtureDir = path.resolve(scriptDir, '../fixtures');

function sha256(bytes) {
  return crypto.createHash('sha256').update(bytes).digest('hex');
}

const PNG_1X1 = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==',
  'base64',
);

// Minimal RIFF/WAVE container with 4 silent 16-bit mono samples at 8 kHz.
function wavBytes() {
  const sampleRate = 8000;
  const samples = Buffer.alloc(8);
  const fmt = Buffer.alloc(24);
  fmt.write('fmt ', 0, 'ascii');
  fmt.writeUInt32LE(16, 4);
  fmt.writeUInt16LE(1, 8); // PCM
  fmt.writeUInt16LE(1, 10); // mono
  fmt.writeUInt32LE(sampleRate, 12);
  fmt.writeUInt32LE(sampleRate * 2, 16);
  fmt.writeUInt16LE(2, 20);
  fmt.writeUInt16LE(16, 22);
  const data = Buffer.alloc(8);
  data.write('data', 0, 'ascii');
  data.writeUInt32LE(samples.length, 4);
  const riff = Buffer.alloc(12);
  riff.write('RIFF', 0, 'ascii');
  riff.writeUInt32LE(4 + fmt.length + data.length + samples.length, 4);
  riff.write('WAVE', 8, 'ascii');
  return Buffer.concat([riff, fmt, data, samples]);
}

// ftyp box with isom/mp42 brands; not a decodable movie.
function mp4Bytes() {
  const payload = Buffer.concat([
    Buffer.from('isom', 'ascii'),
    Buffer.from([0, 0, 2, 0]),
    Buffer.from('isomiso2mp41', 'ascii'),
  ]);
  const header = Buffer.alloc(8);
  header.writeUInt32BE(8 + payload.length, 0);
  header.write('ftyp', 4, 'ascii');
  return Buffer.concat([header, payload]);
}

// ID3v2.3 header with an empty tag followed by one MPEG-1 Layer III frame
// sync word; not a decodable stream.
function mp3Bytes() {
  return Buffer.concat([
    Buffer.from([0x49, 0x44, 0x33, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]),
    Buffer.from([0xff, 0xfb, 0x90, 0x00, 0x00, 0x00, 0x00, 0x00]),
  ]);
}

const samples = [
  {
    file: 'samples/pixel.png',
    bytes: PNG_1X1,
    declaredContentType: 'image/png',
    sniffedKind: 'png',
    outcome: 'allowed',
    note: 'real 1x1 PNG',
  },
  {
    file: 'samples/photo.jpg',
    bytes: Buffer.from([0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46, 0x00, 0x01, 0xff, 0xd9]),
    declaredContentType: 'image/jpeg',
    sniffedKind: 'jpeg',
    outcome: 'allowed',
    note: 'JPEG SOI/EOI signature stub; not a decodable image',
  },
  {
    file: 'samples/clip.mp4',
    bytes: mp4Bytes(),
    declaredContentType: 'video/mp4',
    sniffedKind: 'mp4',
    outcome: 'allowed',
    note: 'ftyp box stub; not a decodable movie',
  },
  {
    file: 'samples/tone.wav',
    bytes: wavBytes(),
    declaredContentType: 'audio/wav',
    sniffedKind: 'wav',
    outcome: 'allowed',
    note: 'minimal RIFF/WAVE container with 4 silent samples',
  },
  {
    file: 'samples/tone.mp3',
    bytes: mp3Bytes(),
    declaredContentType: 'audio/mpeg',
    sniffedKind: 'mp3',
    outcome: 'allowed',
    note: 'ID3 header + frame sync stub; not a decodable stream',
  },
  {
    file: 'samples/subs.vtt',
    bytes: Buffer.from('WEBVTT\n\n00:00:00.000 --> 00:00:01.000\nhello\n', 'utf8'),
    declaredContentType: 'text/vtt',
    sniffedKind: 'vtt',
    outcome: 'allowed',
    note: 'valid WebVTT text',
  },
  {
    file: 'samples/subs.srt',
    bytes: Buffer.from('1\n00:00:00,000 --> 00:00:01,000\nhello\n', 'utf8'),
    declaredContentType: 'application/x-subrip',
    sniffedKind: 'srt',
    outcome: 'allowed',
    note: 'valid SubRip text',
  },
  {
    file: 'samples/login.html',
    bytes: Buffer.from(
      '<!DOCTYPE html><html><head><title>Sign in</title></head><body><form action="/login"></form></body></html>\n',
      'utf8',
    ),
    declaredContentType: 'text/html',
    sniffedKind: 'html',
    outcome: 'unsupported_source',
    note: 'login page, not a direct media file',
  },
  {
    file: 'samples/playlist.m3u8',
    bytes: Buffer.from(
      '#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:10\n#EXTINF:10,\nseg1.ts\n#EXT-X-ENDLIST\n',
      'utf8',
    ),
    declaredContentType: 'application/vnd.apple.mpegurl',
    sniffedKind: 'hls',
    outcome: 'unsupported_source',
    note: 'HLS playlist, not a direct media file',
  },
  {
    file: 'samples/archive.zip',
    bytes: Buffer.from([0x50, 0x4b, 0x03, 0x04, 0x14, 0x00, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00]),
    declaredContentType: 'application/zip',
    sniffedKind: 'unknown',
    outcome: 'unsupported_content_type',
    note: 'ZIP header stub',
  },
  {
    file: 'samples/unknown.bin',
    bytes: Buffer.from([0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09]),
    declaredContentType: 'application/octet-stream',
    sniffedKind: 'unknown',
    outcome: 'unsupported_content_type',
    note: 'unrecognized binary',
  },
];

const manifest = {
  schema_version: 1,
  generated_by: 'experiments/g_link/tools/generate_samples.mjs',
  note:
    'Synthetic GLink content fixtures. Type checks are byte-signature based only; ' +
    'media decoding and full B02 format probing are out of scope for this slice.',
  fixtures: samples.map((sample) => ({
    file: sample.file,
    sha256: sha256(sample.bytes),
    bytes: sample.bytes.length,
    declared_content_type: sample.declaredContentType,
    sniffed_kind: sample.sniffedKind,
    expected_outcome: sample.outcome,
    note: sample.note,
  })),
};

fs.mkdirSync(path.join(fixtureDir, 'samples'), { recursive: true });
for (const sample of samples) {
  fs.writeFileSync(path.join(fixtureDir, sample.file), sample.bytes);
}
fs.writeFileSync(path.join(fixtureDir, 'manifest.json'), `${JSON.stringify(manifest, null, 2)}\n`);
console.log(`wrote ${samples.length} samples and fixtures/manifest.json`);
for (const entry of manifest.fixtures) {
  console.log(`${entry.sha256}  ${entry.bytes.toString().padStart(4)}  ${entry.file}  [${entry.expected_outcome}]`);
}
