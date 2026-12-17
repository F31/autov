#!/usr/bin/env node
// Validate relative Markdown links across the repository.
//   node tests/architecture/check-docs.mjs

import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');

function markdownFiles() {
  const output = execFileSync(
    'git',
    ['ls-files', '-z', '--cached', '--others', '--exclude-standard'],
    { cwd: ROOT, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 },
  );
  return output
    .split('\0')
    .filter((file) => file.endsWith('.md'))
    .map((file) => path.join(ROOT, file))
    .sort();
}

function targetPath(markdownFile, target) {
  let cleaned = target.trim();
  if (cleaned.startsWith('<') && cleaned.endsWith('>')) cleaned = cleaned.slice(1, -1);
  if (/^(?:https?:|mailto:|#)/.test(cleaned)) return null;
  const withoutFragment = cleaned.split('#')[0];
  if (!withoutFragment) return null;
  let decoded = withoutFragment;
  try {
    decoded = decodeURIComponent(withoutFragment);
  } catch {
    // Keep the literal target so the missing-link report is actionable.
  }
  return path.resolve(path.dirname(markdownFile), decoded);
}

function checkLinks() {
  const files = markdownFiles();
  let checked = 0;
  const broken = [];
  for (const file of files) {
    const source = fs.readFileSync(file, 'utf8');
    const relativeFile = path.relative(ROOT, file).replaceAll('\\', '/');
    for (const match of source.matchAll(/\[[^\]]*\]\(([^)]+)\)/g)) {
      const resolved = targetPath(file, match[1]);
      if (!resolved) continue;
      checked += 1;
      if (!fs.existsSync(resolved)) {
        const line = source.slice(0, match.index).split('\n').length;
        broken.push(`${relativeFile}:${line}: ${match[1]}`);
      }
    }
  }
  return { checked, broken };
}

const result = checkLinks();
if (result.broken.length > 0) {
  console.error('FAIL: broken relative Markdown links');
  for (const link of result.broken) console.error(`- ${link}`);
  process.exitCode = 1;
} else {
  console.log(`document-link-check: ${result.checked} links / 0 broken`);
}
