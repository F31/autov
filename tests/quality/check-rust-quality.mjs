#!/usr/bin/env node
// Rust production-code quality audit. Comments, string literals and
// `#[cfg(test)]`/`#[test]` items are removed before scanning so the rules apply
// to production paths only. Run from anywhere:
//   node tests/quality/check-rust-quality.mjs
//   node tests/quality/check-rust-quality.mjs --self-test

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const QUALITY_EXCEPTIONS_PATH = path.join(
  ROOT,
  'docs',
  'development',
  'quality-exceptions.json',
);
const COMPONENT_REGISTRY_PATH = path.join(
  ROOT,
  'docs',
  'architecture',
  'component-registry.json',
);

function maskChars(chars, start, end) {
  for (let index = start; index < end && index < chars.length; index += 1) {
    const character = chars[index];
    if (character !== '\n' && character !== '\r') chars[index] = ' ';
  }
}

function rawStringPrefix(source, index) {
  const previous = index > 0 ? source[index - 1] : '';
  if (previous && /[A-Za-z0-9_]/.test(previous)) return null;
  let cursor = index;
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
}

function sanitizeRust(source) {
  const chars = source.split('');
  const length = chars.length;
  let index = 0;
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
      maskChars(chars, index, index + 2);
      while (cursor < length && depth > 0) {
        if (chars[cursor] === '/' && chars[cursor + 1] === '*') {
          maskChars(chars, cursor, cursor + 2);
          depth += 1;
          cursor += 2;
        } else if (chars[cursor] === '*' && chars[cursor + 1] === '/') {
          maskChars(chars, cursor, cursor + 2);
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
    const raw = rawStringPrefix(source, index);
    if (raw) {
      const closing = source.indexOf(raw.closing, raw.contentStart);
      const end = closing < 0 ? length : closing + raw.closing.length;
      maskChars(chars, index, end);
      index = end;
      continue;
    }
    if (character === '"') {
      let cursor = index + 1;
      chars[index] = ' ';
      while (cursor < length) {
        if (chars[cursor] === '\\') {
          maskChars(chars, cursor, cursor + 2);
          cursor += 2;
          continue;
        }
        const current = chars[cursor];
        if (current === '"') {
          chars[cursor] = ' ';
          cursor += 1;
          break;
        }
        if (current !== '\n' && current !== '\r') chars[cursor] = ' ';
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
        maskChars(chars, index, index + match[0].length);
        index += match[0].length;
        continue;
      }
    }
    index += 1;
  }
  return chars.join('');
}

function findAttributeEnd(source, openBracket) {
  let depth = 0;
  for (let index = openBracket; index < source.length; index += 1) {
    if (source[index] === '[') depth += 1;
    if (source[index] === ']') {
      depth -= 1;
      if (depth === 0) return index;
    }
  }
  return -1;
}

function findMatchingBrace(source, openBrace) {
  let depth = 0;
  for (let index = openBrace; index < source.length; index += 1) {
    if (source[index] === '{') depth += 1;
    if (source[index] === '}') {
      depth -= 1;
      if (depth === 0) return index;
    }
  }
  return -1;
}

function skipWhitespace(source, index) {
  let cursor = index;
  while (cursor < source.length && /\s/.test(source[cursor])) cursor += 1;
  return cursor;
}

function skipAttributes(source, index) {
  let cursor = skipWhitespace(source, index);
  while (source.startsWith('#[', cursor)) {
    const close = findAttributeEnd(source, cursor + 1);
    if (close < 0) break;
    cursor = skipWhitespace(source, close + 1);
  }
  return cursor;
}

function isTestAttribute(content) {
  if (content === 'test') return true;
  if (!content.startsWith('cfg(')) return false;
  if (!/\btest\b/.test(content)) return false;
  return !/not\s*\(\s*test\s*\)/.test(content);
}

function testItemRanges(sanitized) {
  const ranges = [];
  const pattern = /#\s*\[/g;
  let match;
  while ((match = pattern.exec(sanitized)) !== null) {
    const attributeStart = match.index;
    if (ranges.some(([start, end]) => attributeStart >= start && attributeStart < end)) {
      continue;
    }
    const openBracket = sanitized.indexOf('[', attributeStart);
    const close = findAttributeEnd(sanitized, openBracket);
    if (close < 0) continue;
    const content = sanitized.slice(openBracket + 1, close).trim();
    if (!isTestAttribute(content)) continue;
    const itemStart = skipAttributes(sanitized, close + 1);
    const head = sanitized
      .slice(itemStart, itemStart + 240)
      .match(
        /^(?:pub(?:\s*\([^)]*\))?\s+)?(?:async\s+)?(?:unsafe\s+)?(?:const\s+)?(?:extern\s+)?\s*(fn|mod)\b/,
      );
    if (!head) continue;
    const bodyStart = sanitized.indexOf('{', itemStart + head[0].length);
    const semicolon = sanitized.indexOf(';', itemStart + head[0].length);
    if (bodyStart < 0 || (semicolon >= 0 && semicolon < bodyStart)) continue;
    const bodyEnd = findMatchingBrace(sanitized, bodyStart);
    if (bodyEnd < 0) continue;
    ranges.push([attributeStart, bodyEnd + 1]);
  }
  return ranges;
}

export function productionView(source) {
  const sanitized = sanitizeRust(source);
  const ranges = testItemRanges(sanitized);
  const code = sanitized.split('');
  const raw = source.split('');
  for (const [start, end] of ranges) {
    maskChars(code, start, end);
    maskChars(raw, start, end);
  }
  return { code: code.join(''), raw: raw.join('') };
}

function lineNumber(source, index) {
  return source.slice(0, index).split('\n').length;
}

function hasSafetyComment(rawLines, lineIndex) {
  const start = Math.max(0, lineIndex - 3);
  for (let index = start; index <= lineIndex; index += 1) {
    if (/(?:\/\/|\/\*).*SAFETY:/.test(rawLines[index])) return true;
  }
  return false;
}

function auditSource(file, source, registry) {
  const view = productionView(source);
  const issues = [];
  const usedAllowKeys = new Set();
  const regexIssue = (label, pattern, message) => {
    const expression = new RegExp(pattern.source, pattern.flags);
    let match;
    while ((match = expression.exec(view.code)) !== null) {
      issues.push(
        `${file}:${lineNumber(view.code, match.index)}: ${message}: ${match[0].trim()}`,
      );
      if (match[0].length === 0) expression.lastIndex += 1;
    }
  };

  regexIssue('unwrap', /\.\s*unwrap\s*\(/g, 'production path uses unwrap');
  regexIssue('expect', /\.\s*expect\s*\(/g, 'production path uses expect');
  regexIssue('panic', /\bpanic!\s*\(/g, 'production path uses panic!');
  regexIssue('unreachable', /\bunreachable!\s*\(/g, 'production path uses unreachable!');
  regexIssue('todo', /\btodo!\s*\(/g, 'production path uses todo!');
  regexIssue('unimplemented', /\bunimplemented!\s*\(/g, 'production path uses unimplemented!');
  regexIssue(
    'async',
    /\basync\s+(?:fn|move)\b|\.await\b|\basync\s*\{|\btokio::spawn\b/g,
    'production path contains unbounded/unaudited async',
  );
  regexIssue(
    'resource-forget',
    /\b(?:std::)?mem::forget\s*\(|\bBox::leak\s*\(|\.detach\s*\(/g,
    'production path can leak or detach a resource without review',
  );

  const globalAllow = /\#![\s]*\[[\s]*allow\b/g;
  let allowMatch;
  while ((allowMatch = globalAllow.exec(view.code)) !== null) {
    issues.push(
      `${file}:${lineNumber(view.code, allowMatch.index)}: crate/module-level allow is forbidden`,
    );
  }
  const localAllow = /#\s*\[\s*allow\s*\(([^)]*)\)\s*\]/g;
  while ((allowMatch = localAllow.exec(view.code)) !== null) {
    const lints = allowMatch[1]
      .split(',')
      .map((lint) => lint.trim())
      .filter(Boolean);
    for (const lint of lints) {
      const key = `${file}|${lint}`;
      usedAllowKeys.add(key);
      const allowed = registry.allow_attributes.some(
        (entry) => entry.file === file && entry.attribute === lint,
      );
      if (!allowed) {
        issues.push(
          `${file}:${lineNumber(view.code, allowMatch.index)}: unregistered allow(${lint}); add a reviewed exception`,
        );
      }
    }
  }

  const codeLines = view.code.split('\n');
  const rawLines = view.raw.split('\n');
  let unsafeCount = 0;
  for (let lineIndex = 0; lineIndex < codeLines.length; lineIndex += 1) {
    if (!/\bunsafe\b/.test(codeLines[lineIndex])) continue;
    unsafeCount += 1;
    if (!hasSafetyComment(rawLines, lineIndex)) {
      issues.push(
        `${file}:${lineIndex + 1}: unsafe code has no adjacent SAFETY: invariant comment`,
      );
    }
  }

  if (
    /\b(?:std::)?thread::spawn\b/.test(view.code) &&
    !/\.\s*join\s*\(/.test(view.code)
  ) {
    issues.push(`${file}: production thread spawn has no join path in the same file`);
  }
  const detachedFiles = new Set(registry.detached_processes.map((entry) => entry.file));
  if (
    /\bCommand::new\b/.test(view.code) &&
    /\.\s*spawn\s*\(/.test(view.code) &&
    !/\.\s*(?:wait|try_wait|kill)\s*\(|cleanup_child\s*\(/.test(view.code) &&
    !detachedFiles.has(file)
  ) {
    issues.push(`${file}: spawned child process has no wait/kill path and no reviewed exception`);
  }

  return { issues, usedAllowKeys, unsafeCount };
}

function walkRustFiles(directory, output) {
  let entries;
  try {
    entries = fs.readdirSync(directory, { withFileTypes: true });
  } catch {
    return;
  }
  for (const entry of entries) {
    const full = path.join(directory, entry.name);
    if (entry.isDirectory()) {
      walkRustFiles(full, output);
    } else if (entry.isFile() && entry.name.endsWith('.rs')) {
      const relative = path.relative(ROOT, full).replaceAll('\\', '/');
      if (relative.split('/').includes('src')) output.push(relative);
    }
  }
}

function productionFiles() {
  const registry = JSON.parse(fs.readFileSync(COMPONENT_REGISTRY_PATH, 'utf8'));
  const files = [];
  for (const pkg of registry.packages) {
    walkRustFiles(path.join(ROOT, pkg.directory), files);
  }
  return [...new Set(files)].sort();
}

function validateRegistry(registry) {
  const problems = [];
  if (registry.schema_version !== 1) problems.push('quality exceptions schema_version must be 1');
  for (const key of ['allow_attributes', 'unsafe_files', 'detached_processes']) {
    if (!Array.isArray(registry[key])) problems.push(`${key} must be an array`);
  }
  for (const entry of registry.allow_attributes ?? []) {
    for (const field of ['file', 'attribute', 'reason', 'owner', 'reviewed_at']) {
      if (!entry[field] || String(entry[field]).trim() === '') {
        problems.push(`allow_attributes entry is missing ${field}`);
      }
    }
  }
  for (const entry of registry.unsafe_files ?? []) {
    for (const field of ['file', 'notes', 'owner', 'reviewed_at']) {
      if (!entry[field] || String(entry[field]).trim() === '') {
        problems.push(`unsafe_files entry is missing ${field}`);
      }
    }
    if (!Array.isArray(entry.safety_tests) || entry.safety_tests.length === 0) {
      problems.push(`unsafe_files entry ${entry.file} needs safety_tests`);
    }
  }
  for (const entry of registry.detached_processes ?? []) {
    for (const field of ['file', 'reason', 'owner', 'reviewed_at']) {
      if (!entry[field] || String(entry[field]).trim() === '') {
        problems.push(`detached_processes entry is missing ${field}`);
      }
    }
  }
  return problems;
}

function auditRepository(registry) {
  const issues = [...validateRegistry(registry)];
  const usedAllowKeys = new Set();
  const unsafeFiles = [];
  for (const file of productionFiles()) {
    const source = fs.readFileSync(path.join(ROOT, file), 'utf8');
    const result = auditSource(file, source, registry);
    issues.push(...result.issues);
    for (const key of result.usedAllowKeys) usedAllowKeys.add(key);
    if (result.unsafeCount > 0) unsafeFiles.push(file);
  }
  for (const file of unsafeFiles) {
    if (!registry.unsafe_files.some((entry) => entry.file === file)) {
      issues.push(`${file}: production unsafe code has no registered safety-test entry`);
    }
  }
  for (const entry of registry.unsafe_files ?? []) {
    if (!fs.existsSync(path.join(ROOT, entry.file))) {
      issues.push(`${entry.file}: unsafe_files entry points to a missing source file`);
    }
    for (const test of entry.safety_tests ?? []) {
      const testPath = path.join(ROOT, test);
      if (!fs.existsSync(testPath) || !fs.readFileSync(testPath, 'utf8').includes('#[test]')) {
        issues.push(`${entry.file}: safety test ${test} is missing or contains no #[test]`);
      }
    }
  }
  for (const entry of registry.allow_attributes ?? []) {
    if (entry.file && !usedAllowKeys.has(`${entry.file}|${entry.attribute}`)) {
      issues.push(
        `${entry.file}: stale allow exception for ${entry.attribute}; remove it or register the current allow`,
      );
    }
  }
  for (const entry of registry.detached_processes ?? []) {
    if (!fs.existsSync(path.join(ROOT, entry.file))) {
      issues.push(`${entry.file}: detached_processes entry points to a missing source file`);
    }
  }
  return { issues, unsafeFiles };
}

function selfTest(registry) {
  const checks = [
    ['unwrap', 'fn f() { let _ = Some(1).unwrap(); }', 'unwrap'],
    ['expect', 'fn f() { let _ = Some(1).expect("x"); }', 'expect'],
    ['panic', 'fn f() { panic!("x"); }', 'panic'],
    ['unsafe-missing-comment', 'fn f() { unsafe { call(); } }', 'SAFETY'],
    ['global-allow', '#![allow(dead_code)] fn f() {}', 'module-level allow'],
    ['unregistered-allow', '#[allow(dead_code)] fn f() {}', 'unregistered allow'],
    ['async', 'async fn f() {}', 'async'],
    ['thread-join', 'fn f() { let _ = thread::spawn(|| {}); }', 'thread spawn'],
  ];
  const problemCount = [];
  for (const [label, source, expected] of checks) {
    const result = auditSource(`${label}.rs`, source, { ...registry, allow_attributes: [] });
    if (!result.issues.some((issue) => issue.includes(expected))) {
      throw new Error(`quality self-test failed to detect ${label}`);
    }
    problemCount.push(result.issues.length);
  }
  const safeCases = [
    [
      'test-gated-code-is-ignored',
      '#[cfg(test)] mod tests { #[test] fn t() { let _ = Some(1).unwrap(); unsafe { call(); } } }',
    ],
    [
      'safety-comment-is-required',
      'fn f() {\n    // SAFETY: test invariant\n    unsafe { call(); }\n}',
    ],
    [
      'registered-allow-is-accepted',
      '#[allow(dead_code)] fn f() {}',
      [
        {
          file: 'registered-allow-is-accepted.rs',
          attribute: 'dead_code',
          reason: 'test fixture',
          owner: 'tester',
          reviewed_at: '2026-12-17',
        },
      ],
    ],
  ];
  for (const [label, source, allowAttributes] of safeCases) {
    const result = auditSource(`${label}.rs`, source, {
      ...registry,
      allow_attributes: allowAttributes ?? [],
    });
    if (result.issues.length > 0) {
      throw new Error(`quality self-test false positive for ${label}: ${result.issues.join('; ')}`);
    }
  }
  console.log(
    `quality self-test: detected ${problemCount.length} expected fixture violations and passed ${safeCases.length} safe cases`,
  );
}

function main() {
  const registry = JSON.parse(fs.readFileSync(QUALITY_EXCEPTIONS_PATH, 'utf8'));
  if (process.argv.includes('--self-test')) {
    selfTest(registry);
    return;
  }
  const { issues, unsafeFiles } = auditRepository(registry);
  if (issues.length > 0) {
    console.error('FAIL: Rust production quality audit');
    for (const issue of issues) console.error(`- ${issue}`);
    process.exitCode = 1;
    return;
  }
  console.log(
    `quality audit: ${productionFiles().length} production Rust files verified; ${unsafeFiles.length} unsafe files registered; allow exceptions reviewed`,
  );
}

const isMainModule =
  process.argv[1] &&
  pathToFileURL(path.resolve(process.argv[1])).href === import.meta.url;
if (isMainModule) main();
