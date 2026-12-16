#!/usr/bin/env node
// Architecture boundary check for the M0 production workspace.
// It reads Cargo metadata and enforces the crate dependency rules from
// docs/architecture/constraints.md. Run from the repository root:
//   node tests/architecture/check-dependencies.mjs

import { execFileSync } from 'node:child_process';

const EXPECTED_MEMBERS = new Map([
  ['autov-contracts', 'contracts/'],
  ['autov-kernel', 'kernel/'],
  ['autov-core', 'components/'],
  ['autov-infra', 'storage/'],
  ['autov-providers', 'providers/'],
  ['autov-app', 'apps/'],
]);

const ALLOWED_WORKSPACE_DEPS = new Map([
  ['autov-contracts', new Set()],
  ['autov-kernel', new Set(['autov-contracts'])],
  ['autov-core', new Set(['autov-contracts'])],
  ['autov-infra', new Set(['autov-contracts'])],
  ['autov-providers', new Set(['autov-contracts'])],
  ['autov-app', new Set(['autov-contracts', 'autov-kernel', 'autov-core', 'autov-infra', 'autov-providers'])],
]);

const FORBIDDEN_EXTERNAL = new Map([
  ['autov-contracts', new Set(['rusqlite', 'libsqlite3-sys', 'windows-sys', 'skia-safe', 'tauri', 'reqwest'])],
  ['autov-kernel', new Set(['rusqlite', 'libsqlite3-sys', 'skia-safe', 'tauri', 'reqwest'])],
  ['autov-core', new Set(['rusqlite', 'libsqlite3-sys', 'windows-sys', 'skia-safe', 'tauri', 'reqwest'])],
  ['autov-infra', new Set(['skia-safe', 'tauri', 'reqwest'])],
  ['autov-providers', new Set(['rusqlite', 'libsqlite3-sys', 'windows-sys', 'tauri', 'reqwest'])],
  ['autov-app', new Set()],
]);

function validate(packages) {
  const violations = [];
  const byName = new Map();
  for (const pkg of packages) {
    if (byName.has(pkg.name)) violations.push(`duplicate package: ${pkg.name}`);
    byName.set(pkg.name, pkg);
  }
  for (const [name, dir] of EXPECTED_MEMBERS) {
    const pkg = byName.get(name);
    if (!pkg) {
      violations.push(`missing workspace package: ${name}`);
      continue;
    }
    const normalized = pkg.manifest_path.replaceAll('\\', '/');
    if (!normalized.includes(`/${dir}`) && !normalized.includes(`\\${dir}`)) {
      // Cargo may report relative paths on some platforms; compare from the
      // segment after the last workspace root is not reliable, so use path
      // segments instead.
      const segments = normalized.split('/');
      if (!segments.includes(dir.replace('/', ''))) {
        violations.push(`${name} is outside expected directory ${dir}`);
      }
    }
    if (normalized.includes('/experiments/')) {
      violations.push(`${name} is placed under experiments/`);
    }
  }
  for (const pkg of packages) {
    if (!EXPECTED_MEMBERS.has(pkg.name)) {
      violations.push(`unexpected workspace package: ${pkg.name}`);
      continue;
    }
    const allowed = ALLOWED_WORKSPACE_DEPS.get(pkg.name);
    const forbidden = FORBIDDEN_EXTERNAL.get(pkg.name);
    for (const dep of pkg.dependencies ?? []) {
      if (byName.has(dep.name) && !allowed.has(dep.name)) {
        violations.push(`${pkg.name} -> ${dep.name} is not an allowed workspace dependency`);
      }
      if (forbidden.has(dep.name)) {
        violations.push(`${pkg.name} -> ${dep.name} is a forbidden infrastructure/UI dependency`);
      }
    }
  }
  const edges = new Map([...byName.keys()].map((name) => [name, []]));
  for (const pkg of packages) {
    for (const dep of pkg.dependencies ?? []) {
      if (byName.has(dep.name)) edges.get(pkg.name).push(dep.name);
    }
  }
  const state = new Map();
  const visit = (name) => {
    state.set(name, 1);
    for (const next of edges.get(name) ?? []) {
      if (state.get(next) === 1) {
        violations.push(`workspace dependency cycle: ${name} -> ${next}`);
      } else if (!state.get(next)) {
        visit(next);
      }
    }
    state.set(name, 2);
  };
  for (const name of edges.keys()) if (!state.get(name)) visit(name);
  return violations;
}

function selfTest() {
  const base = (name, deps = []) => ({
    name,
    manifest_path: `/repo/${EXPECTED_MEMBERS.get(name)}Cargo.toml`,
    dependencies: deps.map((dependency) => ({ name: dependency })),
  });
  const violations = validate([
    base('autov-contracts', ['rusqlite']),
    base('autov-core', ['autov-contracts', 'autov-infra']),
    base('autov-providers', ['autov-contracts', 'autov-core']),
    base('autov-app', ['autov-contracts']),
    base('autov-kernel', ['autov-contracts']),
    base('autov-infra', ['autov-contracts']),
  ]);
  const expected = [
    'autov-contracts -> rusqlite',
    'autov-core -> autov-infra',
    'autov-providers -> autov-core',
  ];
  for (const token of expected) {
    if (!violations.some((violation) => violation.includes(token))) {
      throw new Error(`self-test failed to detect violation: ${token}`);
    }
  }
  console.log(`dependency-check self-test: detected ${violations.length} expected fixture violations`);
}

if (process.argv.includes('--self-test')) {
  selfTest();
  process.exit(0);
}

const metadata = JSON.parse(
  execFileSync(
    'cargo',
    ['metadata', '--no-deps', '--format-version', '1', '--manifest-path', 'Cargo.toml'],
    { encoding: 'utf8', maxBuffer: 16 * 1024 * 1024 },
  ),
);
const memberIds = new Set(metadata.workspace_members);
const packages = metadata.packages.filter((pkg) => memberIds.has(pkg.id));
if (packages.some((pkg) => pkg.manifest_path.replaceAll('\\', '/').includes('/experiments/'))) {
  console.error('FAIL: experiments are part of the production workspace');
  process.exit(1);
}
const violations = validate(packages);
if (violations.length > 0) {
  console.error('FAIL: architecture dependency violations');
  for (const violation of violations) console.error(`- ${violation}`);
  process.exit(1);
}
console.log(`dependency-check: ${packages.length} workspace packages verified`);
console.log('dependency-check: contracts/core/kernel/infra/providers boundaries passed');
