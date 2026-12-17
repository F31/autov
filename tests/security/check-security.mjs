#!/usr/bin/env node
// Commit-time security scan for secrets, sensitive addresses, debug residue and
// external process parameterization.
//
//   node tests/security/check-security.mjs
//   node tests/security/check-security.mjs --self-test

import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { productionView } from '../quality/check-rust-quality.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const POLICY_PATH = path.join(ROOT, 'docs', 'security', 'supply-chain-policy.json');
const COMPONENT_REGISTRY_PATH = path.join(
  ROOT,
  'docs',
  'architecture',
  'component-registry.json',
);

const SECRET_PATTERNS = [
  ['private-key', /-----BEGIN [A-Z ]*PRIVATE KEY-----/],
  ['aws-access-key', /\bAKIA[0-9A-Z]{16}\b/],
  ['github-token', /\b(?:gh[pousr]_[A-Za-z0-9]{36,}|github_pat_[A-Za-z0-9_]{30,})\b/],
  ['slack-token', /\bxox[baprs]-[A-Za-z0-9-]{20,}\b/],
  ['google-api-key', /\bAIza[0-9A-Za-z_-]{35}\b/],
  ['stripe-secret', /\bsk_(?:live|test)_[0-9A-Za-z]{16,}\b/],
  ['jwt', /\beyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\b/],
  [
    'credential-assignment',
    /\b(?:api[_-]?key|access[_-]?token|secret[_-]?key|client[_-]?secret|password|passwd)\b\s*[:=]\s*["'][^"'\s]{16,}["']/i,
  ],
  ['bearer-token', /\bBearer\s+[A-Za-z0-9._~+/=-]{20,}/],
];

const SENSITIVE_ADDRESS_PATTERNS = [
  ['url-credentials', /\bhttps?:\/\/[^\s/:@]+:[^\s/:@]+@/],
  [
    'private-ipv4',
    /\b(?:10\.\d{1,3}\.\d{1,3}\.\d{1,3}|192\.168\.\d{1,3}\.\d{1,3}|172\.(?:1[6-9]|2\d|3[01])\.\d{1,3}\.\d{1,3}|127\.\d{1,3}\.\d{1,3}\.\d{1,3}|169\.254\.\d{1,3}\.\d{1,3})\b/,
  ],
  ['private-ipv6', /\[(?:fc|fd)[0-9a-f]{2}:[^\]]*\]|\[::1\]/i],
];

function readRelative(relative) {
  return fs.readFileSync(path.join(ROOT, relative), 'utf8');
}

function lineNumber(source, index) {
  return source.slice(0, index).split('\n').length;
}

function maskComments(source) {
  const chars = source.split('');
  const length = chars.length;
  let index = 0;
  const mask = (start, end) => {
    for (let cursor = start; cursor < end; cursor += 1) {
      if (chars[cursor] !== '\n' && chars[cursor] !== '\r') chars[cursor] = ' ';
    }
  };
  const rawPrefix = (at) => {
    const previous = at > 0 ? source[at - 1] : '';
    if (previous && /[A-Za-z0-9_]/.test(previous)) return null;
    let cursor = at;
    if ((source[cursor] === 'b' || source[cursor] === 'c') && source[cursor + 1] === 'r') {
      cursor += 2;
    } else if (source[cursor] === 'r') {
      cursor += 1;
    } else {
      return null;
    }
    let hashes = 0;
    while (source[cursor + hashes] === '#') hashes += 1;
    if (source[cursor + hashes] !== '"') return null;
    return { contentStart: cursor + hashes + 1, closing: `"${'#'.repeat(hashes)}` };
  };
  while (index < length) {
    const character = chars[index];
    if (character === '/' && chars[index + 1] === '/') {
      let cursor = index;
      while (cursor < length && chars[cursor] !== '\n') {
        if (chars[cursor] !== '\r') chars[cursor] = ' ';
        cursor += 1;
      }
      index = cursor;
      continue;
    }
    if (character === '/' && chars[index + 1] === '*') {
      let depth = 1;
      let cursor = index + 2;
      mask(index, index + 2);
      while (cursor < length && depth > 0) {
        if (chars[cursor] === '/' && chars[cursor + 1] === '*') {
          mask(cursor, cursor + 2);
          depth += 1;
          cursor += 2;
        } else if (chars[cursor] === '*' && chars[cursor + 1] === '/') {
          mask(cursor, cursor + 2);
          depth -= 1;
          cursor += 2;
        } else {
          if (chars[cursor] !== '\n' && chars[cursor] !== '\r') chars[cursor] = ' ';
          cursor += 1;
        }
      }
      index = cursor;
      continue;
    }
    const raw = rawPrefix(index);
    if (raw) {
      const closing = source.indexOf(raw.closing, raw.contentStart);
      index = closing < 0 ? length : closing + raw.closing.length;
      continue;
    }
    if (character === '"') {
      let cursor = index + 1;
      while (cursor < length) {
        if (chars[cursor] === '\\') {
          cursor += 2;
          continue;
        }
        if (chars[cursor] === '"') {
          cursor += 1;
          break;
        }
        cursor += 1;
      }
      index = cursor;
      continue;
    }
    if (character === "'") {
      const match = source
        .slice(index, index + 16)
        .match(/^'(?:\\u\{[0-9a-fA-F]+\}|\\.|[^\\'\n])'/u);
      if (match) {
        index += match[0].length;
        continue;
      }
    }
    index += 1;
  }
  return chars.join('');
}

function gitFiles() {
  return execFileSync(
    'git',
    ['ls-files', '-z', '--cached', '--others', '--exclude-standard'],
    { cwd: ROOT, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 },
  )
    .split('\0')
    .filter(Boolean)
    .map((file) => file.replaceAll('\\', '/'));
}

function scanPatterns(text, patterns) {
  const issues = [];
  for (const [label, pattern] of patterns) {
    const match = pattern.exec(text);
    if (match) issues.push({ label, line: lineNumber(text, match.index) });
  }
  return issues;
}

function secretIssues(file, text) {
  return scanPatterns(text, SECRET_PATTERNS).map(
    ({ label, line }) => `${file}:${line}: possible ${label} committed`,
  );
}

function addressIssues(file, raw) {
  return scanPatterns(maskComments(raw), SENSITIVE_ADDRESS_PATTERNS).map(
    ({ label, line }) => `${file}:${line}: production code contains sensitive address ${label}`,
  );
}

function debugResidueIssues(file, raw, code, policy) {
  const issues = [];
  const debugAllowlist = new Set(
    (policy.debug_output_allowlist ?? []).map((entry) => entry.file),
  );
  const isCli = /(?:^|\/)src\/bin\//.test(file);
  for (const [label, pattern] of [
    ['dbg!', /\bdbg!\s*\(/g],
    ['todo!', /\btodo!\s*\(/g],
    ['unimplemented!', /\bunimplemented!\s*\(/g],
  ]) {
    const match = pattern.exec(code);
    if (match) issues.push(`${file}:${lineNumber(code, match.index)}: debug residue ${label}`);
  }
  if (!isCli && !debugAllowlist.has(file)) {
    for (const [label, pattern] of [
      ['println!', /\bprintln!\s*\(/g],
      ['eprintln!', /\beprintln!\s*\(/g],
    ]) {
      const match = pattern.exec(code);
      if (match) {
        issues.push(`${file}:${lineNumber(code, match.index)}: debug output ${label}`);
      }
    }
  }
  const marker = /\b(?:TODO|FIXME|HACK|XXX)\b/.exec(raw);
  if (marker) {
    issues.push(`${file}:${lineNumber(raw, marker.index)}: unresolved debug marker ${marker[0]}`);
  }
  return issues;
}

function processIssues(file, code) {
  const issues = [];
  for (const match of code.matchAll(/Command::new\(\s*"([^"]+)"\s*\)/g)) {
    const program = match[1];
    if (
      /^(?:cmd(?:\.exe)?|powershell(?:\.exe)?|pwsh(?:\.exe)?|sh|bash)$/i.test(program) ||
      /[\s&|;<>]/.test(program)
    ) {
      issues.push(
        `${file}:${lineNumber(code, match.index)}: external process uses shell-like literal ${JSON.stringify(program)}`,
      );
    }
  }
  for (const match of code.matchAll(/\.(?:arg|args)\(\s*(?:\[[^\]]*)?["'](?:\/c|-c)["']/g)) {
    issues.push(
      `${file}:${lineNumber(code, match.index)}: external process uses shell flag ${match[0]}`,
    );
  }
  return issues;
}

function walkProductionRust(directory, output) {
  let entries;
  try {
    entries = fs.readdirSync(directory, { withFileTypes: true });
  } catch {
    return;
  }
  for (const entry of entries) {
    const full = path.join(directory, entry.name);
    if (entry.isDirectory()) {
      walkProductionRust(full, output);
    } else if (entry.isFile() && entry.name.endsWith('.rs')) {
      const relative = path.relative(ROOT, full).replaceAll('\\', '/');
      if (relative.split('/').includes('src')) output.push(relative);
    }
  }
}

function productionRustFiles() {
  const registry = JSON.parse(fs.readFileSync(COMPONENT_REGISTRY_PATH, 'utf8'));
  const files = [];
  for (const pkg of registry.packages) {
    walkProductionRust(path.join(ROOT, pkg.directory), files);
  }
  return [...new Set(files)].sort();
}

function loadPolicy() {
  const policy = JSON.parse(fs.readFileSync(POLICY_PATH, 'utf8'));
  if (policy.schema_version !== 1) throw new Error('security policy schema_version must be 1');
  if (!Array.isArray(policy.debug_output_allowlist)) {
    throw new Error('debug_output_allowlist must be an array');
  }
  return policy;
}

function selfTest() {
  const policy = { debug_output_allowlist: [] };
  const secret = secretIssues(
    'probe.txt',
    'token = "AKIA' + 'ABCDEFGHIJKLMNOP"',
  );
  if (!secret.some((issue) => issue.includes('aws-access-key'))) {
    throw new Error('security self-test failed to detect a test secret');
  }
  if (
    !addressIssues('probe.rs', 'let url = "https://user:pass@example.com/file";').some((issue) =>
      issue.includes('url-credentials'),
    )
  ) {
    throw new Error('security self-test failed to detect URL credentials');
  }
  if (
    !addressIssues('probe.rs', 'let host = "http://10.0.0.1/file";').some((issue) =>
      issue.includes('private-ipv4'),
    )
  ) {
    throw new Error('security self-test failed to detect a private address');
  }
  if (
    !debugResidueIssues(
      'probe.rs',
      'fn f() { dbg!(1); println!("debug"); TODO }',
      'fn f() { dbg!(1); println!("debug"); TODO }',
      policy,
    ).some((issue) => issue.includes('dbg!'))
  ) {
    throw new Error('security self-test failed to detect debug residue');
  }
  if (
    !processIssues(
      'probe.rs',
      'Command::new("cmd").arg("/c").arg("dir");',
    ).some((issue) => issue.includes('shell-like literal'))
  ) {
    throw new Error('security self-test failed to detect shell invocation');
  }
  const safeProcess = processIssues(
    'probe.rs',
    'Command::new(program).args(args);',
  );
  if (safeProcess.length > 0) {
    throw new Error('security self-test false positive for argument-vector process');
  }
  console.log('security self-test: secret, address, debug and process fixtures passed');
}

function main() {
  const policy = loadPolicy();
  if (process.argv.includes('--self-test')) {
    selfTest();
    return;
  }
  const issues = [];
  let scannedFiles = 0;
  for (const file of gitFiles()) {
    const full = path.join(ROOT, file);
    let buffer;
    try {
      buffer = fs.readFileSync(full);
    } catch {
      continue;
    }
    if (buffer.length > 4 * 1024 * 1024 || buffer.includes(0)) continue;
    const text = buffer.toString('utf8');
    issues.push(...secretIssues(file, text));
    scannedFiles += 1;
  }
  const production = productionRustFiles();
  for (const file of production) {
    const source = readRelative(file);
    const view = productionView(source);
    issues.push(
      ...addressIssues(file, view.raw),
      ...debugResidueIssues(file, view.raw, view.code, policy),
      ...processIssues(file, view.code),
    );
  }
  if (issues.length > 0) {
    console.error('FAIL: security scan');
    for (const issue of issues) console.error(`- ${issue}`);
    process.exitCode = 1;
    return;
  }
  console.log(
    `security scan: ${scannedFiles} text files, ${production.length} production Rust files verified`,
  );
}

main();
