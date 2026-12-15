#!/usr/bin/env node
// Verifies the GLink fixture manifest and the test-only TLS certificate chain
// with node:crypto only (no external requests, no external dependencies).

import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const fixtureDir = path.resolve(scriptDir, '../fixtures');

function sha256(bytes) {
  return crypto.createHash('sha256').update(bytes).digest('hex');
}

const manifest = JSON.parse(fs.readFileSync(path.join(fixtureDir, 'manifest.json'), 'utf8'));
let failures = 0;
for (const entry of manifest.fixtures) {
  const bytes = fs.readFileSync(path.join(fixtureDir, entry.file));
  const digest = sha256(bytes);
  if (bytes.length !== entry.bytes || digest !== entry.sha256) {
    failures += 1;
    console.error(`MISMATCH ${entry.file}: bytes=${bytes.length} sha256=${digest}`);
  } else {
    console.log(`ok ${entry.file} bytes=${bytes.length} sha256=${digest}`);
  }
}

const caDer = fs.readFileSync(path.join(fixtureDir, 'tls/ca.der'));
const serverDer = fs.readFileSync(path.join(fixtureDir, 'tls/server.der'));
const ca = new crypto.X509Certificate(caDer);
const server = new crypto.X509Certificate(serverDer);
const chainValid = server.verify(ca.publicKey);
const coversFilesTest = Boolean(server.checkHost('files.test'));
const coversOtherTest = Boolean(server.checkHost('other.test'));
if (!chainValid || !coversFilesTest || coversOtherTest) {
  failures += 1;
  console.error('TLS fixture mismatch');
}
console.log(`tls ca.sha256=${sha256(caDer)} server.sha256=${sha256(serverDer)}`);
console.log(`tls chainValid=${chainValid} coversFilesTest=${coversFilesTest} coversOtherTest=${coversOtherTest}`);
console.log(`tls server subject=${server.subject} san=${server.subjectAltName} validTo=${server.validTo}`);

if (failures > 0) {
  console.error(`${failures} fixture verification failure(s)`);
  process.exit(1);
}
console.log(`fixture verification passed (${manifest.fixtures.length} samples + TLS chain)`);
