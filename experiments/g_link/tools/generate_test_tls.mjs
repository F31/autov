#!/usr/bin/env node
// Generates the test-only CA and server certificate used by the GLink fixture.
//
// These certificates are NOT secrets and must never be trusted outside the
// isolated experiment. No openssl binary is required: RSA keys come from
// node:crypto, and the small DER encoder below builds X.509 v3 structures.
//
// Usage: node experiments/g_link/tools/generate_test_tls.mjs
// Output: experiments/g_link/fixtures/tls/{ca.der,server.der,server.key.der}

import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const fixtureDir = path.resolve(scriptDir, '../fixtures/tls');

// --- Minimal ASN.1 DER encoding (definite length only) ---
function derLength(length) {
  if (length < 0x80) return Buffer.from([length]);
  const octets = [];
  let remaining = length;
  while (remaining > 0) {
    octets.unshift(remaining & 0xff);
    remaining = Math.floor(remaining / 256);
  }
  return Buffer.from([0x80 | octets.length, ...octets]);
}

function tlv(tag, content) {
  return Buffer.concat([Buffer.from([tag]), derLength(content.length), content]);
}

function sequence(...parts) {
  return tlv(0x30, Buffer.concat(parts));
}

function integer(value) {
  const bytes = typeof value === 'number' ? numberToBuffer(value) : Buffer.from(value);
  const padded = bytes[0] & 0x80 ? Buffer.concat([Buffer.from([0]), bytes]) : bytes;
  return tlv(0x02, padded);
}

function numberToBuffer(value) {
  const octets = [];
  let remaining = value;
  while (remaining > 0) {
    octets.unshift(remaining & 0xff);
    remaining = Math.floor(remaining / 256);
  }
  return Buffer.from(octets.length === 0 ? [0] : octets);
}

function oid(dotted) {
  const arcs = dotted.split('.').map(Number);
  const out = [arcs[0] * 40 + arcs[1]];
  for (const arc of arcs.slice(2)) {
    const chunks = [arc & 0x7f];
    let remaining = Math.floor(arc / 128);
    while (remaining > 0) {
      chunks.unshift((remaining & 0x7f) | 0x80);
      remaining = Math.floor(remaining / 128);
    }
    out.push(...chunks);
  }
  return tlv(0x06, Buffer.from(out));
}

function utf8(value) {
  return tlv(0x0c, Buffer.from(value, 'utf8'));
}

function utcTime(date) {
  const pad = (n) => String(n).padStart(2, '0');
  const text =
    String(date.getUTCFullYear()).slice(2) +
    pad(date.getUTCMonth() + 1) +
    pad(date.getUTCDate()) +
    pad(date.getUTCHours()) +
    pad(date.getUTCMinutes()) +
    pad(date.getUTCSeconds()) +
    'Z';
  return tlv(0x17, Buffer.from(text, 'ascii'));
}

function octetString(content) {
  return tlv(0x04, content);
}

function bitString(content, unusedBits = 0) {
  return tlv(0x03, Buffer.concat([Buffer.from([unusedBits]), content]));
}

function booleanTrue() {
  return Buffer.from([0x01, 0x01, 0xff]);
}

function nullValue() {
  return Buffer.from([0x05, 0x00]);
}

function contextExplicit(tagNumber, content) {
  return tlv(0xa0 | tagNumber, content);
}

function name(commonName) {
  return sequence(tlv(0x31, sequence(oid('2.5.4.3'), utf8(commonName))));
}

function extension(dotted, critical, value) {
  const parts = [oid(dotted)];
  if (critical) parts.push(booleanTrue());
  parts.push(octetString(value));
  return sequence(...parts);
}

const SHA256_WITH_RSA = sequence(oid('1.2.840.113549.1.1.11'), nullValue());
const basicConstraintsCa = sequence(booleanTrue());
const basicConstraintsLeaf = sequence();
// KeyUsage bits (MSB first): digitalSignature(0), keyEncipherment(2),
// keyCertSign(5), cRLSign(6).
const keyUsageLeaf = bitString(Buffer.from([0xa0]), 5);
const keyUsageCa = bitString(Buffer.from([0x86]), 1);
const extendedKeyUsageServerAuth = sequence(oid('1.3.6.1.5.5.7.3.1'));

function subjectAltName(entries) {
  const parts = [];
  for (const entry of entries) {
    if (entry.dns) parts.push(tlv(0x82, Buffer.from(entry.dns, 'ascii')));
    if (entry.ipv4) parts.push(tlv(0x87, Buffer.from(entry.ipv4.split('.').map(Number))));
  }
  return sequence(...parts);
}

function buildCertificate({ serial, issuerName, subjectName, subjectPublicKeyDer, extensions, signerKey }) {
  const notBefore = utcTime(new Date(Date.UTC(2025, 0, 1, 0, 0, 0)));
  const notAfter = utcTime(new Date(Date.UTC(2036, 0, 1, 0, 0, 0)));
  const tbs = sequence(
    contextExplicit(0, integer(2)), // version v3
    integer(serial),
    SHA256_WITH_RSA,
    issuerName,
    sequence(notBefore, notAfter),
    subjectName,
    subjectPublicKeyDer,
    contextExplicit(3, sequence(...extensions)),
  );
  const signature = crypto.sign('sha256', tbs, signerKey);
  return sequence(tbs, SHA256_WITH_RSA, bitString(signature));
}

// --- Generate CA and server credentials ---
const caKeys = crypto.generateKeyPairSync('rsa', { modulusLength: 2048 });
const serverKeys = crypto.generateKeyPairSync('rsa', { modulusLength: 2048 });

const caSpki = caKeys.publicKey.export({ type: 'spki', format: 'der' });
const serverSpki = serverKeys.publicKey.export({ type: 'spki', format: 'der' });
const serverKeyPkcs8 = serverKeys.privateKey.export({ type: 'pkcs8', format: 'der' });

const caSubject = name('autov-glink-test-ca');
const caCertificate = buildCertificate({
  serial: 1,
  issuerName: caSubject,
  subjectName: caSubject,
  subjectPublicKeyDer: caSpki,
  extensions: [
    extension('2.5.29.19', true, basicConstraintsCa),
    extension('2.5.29.15', true, keyUsageCa),
  ],
  signerKey: caKeys.privateKey,
});

const serverCertificate = buildCertificate({
  serial: 2,
  issuerName: caSubject,
  subjectName: name('autov-glink-test'),
  subjectPublicKeyDer: serverSpki,
  extensions: [
    extension('2.5.29.19', true, basicConstraintsLeaf),
    extension('2.5.29.15', true, keyUsageLeaf),
    extension('2.5.29.37', false, extendedKeyUsageServerAuth),
    extension(
      '2.5.29.17',
      false,
      subjectAltName([{ dns: 'files.test' }, { dns: 'localhost' }, { ipv4: '127.0.0.1' }]),
    ),
  ],
  signerKey: caKeys.privateKey,
});

// Verify with node:crypto before writing anything.
const caX509 = new crypto.X509Certificate(caCertificate);
const serverX509 = new crypto.X509Certificate(serverCertificate);
if (!serverX509.verify(caX509.publicKey)) {
  throw new Error('generated server certificate does not verify against the CA');
}
if (!serverX509.checkHost('files.test')) {
  throw new Error('generated server certificate does not cover files.test');
}
if (serverX509.checkHost('other.test')) {
  throw new Error('generated server certificate must not cover other.test');
}

fs.mkdirSync(fixtureDir, { recursive: true });
fs.writeFileSync(path.join(fixtureDir, 'ca.der'), caCertificate);
fs.writeFileSync(path.join(fixtureDir, 'server.der'), serverCertificate);
fs.writeFileSync(path.join(fixtureDir, 'server.key.der'), serverKeyPkcs8);

console.log(`wrote ${fixtureDir}`);
console.log(`ca.der ${caCertificate.length} bytes`);
console.log(`server.der ${serverCertificate.length} bytes`);
console.log(`server.key.der ${serverKeyPkcs8.length} bytes`);
console.log(`server subject: ${serverX509.subject}`);
console.log(`server san: ${serverX509.subjectAltName}`);
console.log(`valid until: ${serverX509.validTo}`);
