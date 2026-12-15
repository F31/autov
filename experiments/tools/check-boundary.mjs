#!/usr/bin/env node
// Checks that production manifests do not reference experiment packages or
// experiment paths. Experiment code lives in its own Cargo workspace and must
// never become a production dependency.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const repoRoot = path.resolve(fileURLToPath(new URL('../..', import.meta.url)));
const experimentsRoot = path.join(repoRoot, 'experiments');
const skipDirectories = new Set(['.git', 'target', 'node_modules', 'dist', 'coverage']);

function walk(directory) {
  if (!fs.existsSync(directory)) return [];
  return fs.readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    if (skipDirectories.has(entry.name)) return [];
    const fullPath = path.join(directory, entry.name);
    if (entry.isDirectory()) return walk(fullPath);
    return [fullPath];
  });
}

function experimentPackageNames() {
  if (!fs.existsSync(experimentsRoot)) return [];
  return fs
    .readdirSync(experimentsRoot, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => path.join(experimentsRoot, entry.name, 'Cargo.toml'))
    .filter((cargoFile) => fs.existsSync(cargoFile))
    .map((cargoFile) => {
      const text = fs.readFileSync(cargoFile, 'utf8');
      const match = text.match(/^\s*name\s*=\s*"([^"]+)"/m);
      return match?.[1];
    })
    .filter(Boolean);
}

function productionManifests() {
  return walk(repoRoot)
    .filter((file) => !file.startsWith(experimentsRoot + path.sep))
    .filter((file) => ['Cargo.toml', 'package.json', 'pnpm-workspace.yaml'].includes(path.basename(file)));
}

const names = experimentPackageNames();
const manifests = productionManifests();
const violations = [];

for (const manifest of manifests) {
  const text = fs.readFileSync(manifest, 'utf8');
  const relative = path.relative(repoRoot, manifest);
  for (const name of names) {
    if (text.includes(name)) {
      violations.push(`${relative} references experiment package "${name}"`);
    }
  }
  if (/(^|[\s"'=])experiments\//m.test(text) || text.includes('path = "../experiments')) {
    violations.push(`${relative} references an experiments/ path`);
  }
}

console.log(`Production manifests checked: ${manifests.length}`);
console.log(`Experiment packages: ${names.length === 0 ? '(none)' : names.join(', ')}`);

if (manifests.length === 0) {
  console.log('No production manifests exist yet; boundary check passes vacuously.');
}

if (violations.length > 0) {
  console.error('Experiment isolation violations:');
  for (const violation of violations) console.error(`- ${violation}`);
  process.exit(1);
}

console.log('Experiment isolation check passed.');
