#!/usr/bin/env node
// Architecture boundary check for the M0 production workspace.
// It reads Cargo metadata and enforces the crate dependency rules from
// docs/architecture/constraints.md. Run from the repository root:
//   node tests/architecture/check-dependencies.mjs

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const REGISTRY_PATH = path.join(ROOT, 'docs', 'architecture', 'component-registry.json');
const REGISTRY = JSON.parse(fs.readFileSync(REGISTRY_PATH, 'utf8'));
const EXPECTED_MEMBERS = new Map(REGISTRY.packages.map((pkg) => [pkg.name, pkg.directory]));
const ALLOWED_WORKSPACE_DEPS = new Map(
  REGISTRY.packages.map((pkg) => [pkg.name, new Set(pkg.allowed_workspace_dependencies)]),
);
const FORBIDDEN_EXTERNAL = new Map(
  REGISTRY.packages.map((pkg) => [pkg.name, new Set(pkg.forbidden_external_dependencies)]),
);
const REQUIRED_RULES = new Set([
  'required-directories',
  'workspace-membership',
  'domain-no-infrastructure',
  'dependency-direction',
  'cycle-free',
  'experiment-isolation',
]);

function validateRegistry(registry) {
  const violations = [];
  if (registry.schema_version !== 1) {
    violations.push('component registry schema_version must be 1');
  }
  if (!Array.isArray(registry.required_directories)) {
    violations.push('component registry required_directories must be an array');
  } else {
    for (const directory of registry.required_directories) {
      const fullPath = path.join(ROOT, directory);
      if (!fs.existsSync(fullPath) || !fs.statSync(fullPath).isDirectory()) {
        violations.push(`required directory is missing: ${directory}`);
      }
    }
  }
  if (!Array.isArray(registry.packages) || registry.packages.length === 0) {
    violations.push('component registry packages must be a non-empty array');
    return violations;
  }
  const names = new Set();
  for (const pkg of registry.packages) {
    if (!pkg.name || !pkg.directory || !pkg.layer) {
      violations.push('component registry package entries need name/directory/layer');
      continue;
    }
    if (names.has(pkg.name)) violations.push(`duplicate registry package: ${pkg.name}`);
    names.add(pkg.name);
    for (const dependency of pkg.allowed_workspace_dependencies ?? []) {
      if (!registry.packages.some((candidate) => candidate.name === dependency)) {
        violations.push(`${pkg.name} allowlists unknown workspace dependency ${dependency}`);
      }
    }
    for (const dependency of pkg.forbidden_external_dependencies ?? []) {
      if (typeof dependency !== 'string' || dependency.trim() === '') {
        violations.push(`${pkg.name} has an invalid forbidden external dependency`);
      }
    }
  }
  if (!Array.isArray(registry.rule_matrix)) {
    violations.push('component registry rule_matrix must be an array');
    return violations;
  }
  const ruleIds = new Set();
  for (const rule of registry.rule_matrix) {
    if (!rule.id || !rule.check || !rule.evidence) {
      violations.push('component registry rule entries need id/check/evidence');
      continue;
    }
    if (ruleIds.has(rule.id)) violations.push(`duplicate registry rule: ${rule.id}`);
    ruleIds.add(rule.id);
  }
  for (const required of REQUIRED_RULES) {
    if (!ruleIds.has(required)) violations.push(`component registry misses rule: ${required}`);
  }
  return violations;
}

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
  const registryViolations = validateRegistry(REGISTRY);
  if (registryViolations.length > 0) {
    throw new Error(`registry self-test failed: ${registryViolations.join('; ')}`);
  }
  const missingDirectoryRegistry = structuredClone(REGISTRY);
  missingDirectoryRegistry.required_directories.push('__missing_directory__');
  if (
    !validateRegistry(missingDirectoryRegistry).some((violation) =>
      violation.includes('__missing_directory__'),
    )
  ) {
    throw new Error('registry self-test failed to detect a missing required directory');
  }
  const base = (name, deps = []) => ({
    name,
    manifest_path: `/repo/${EXPECTED_MEMBERS.get(name)}Cargo.toml`,
    dependencies: deps.map((dependency) => ({ name: dependency })),
  });
  const app = base('autov-app', ['autov-contracts']);
  app.manifest_path = '/repo/experiments/apps/Cargo.toml';
  const violations = validate([
    base('autov-contracts', ['rusqlite']),
    base('autov-kernel', ['autov-contracts', 'autov-core']),
    base('autov-core', ['autov-contracts', 'autov-infra', 'autov-kernel']),
    base('autov-infra', ['autov-contracts']),
    base('autov-providers', ['autov-contracts', 'autov-core', 'tauri']),
    app,
  ]);
  const expected = [
    'autov-contracts -> rusqlite',
    'autov-core -> autov-infra',
    'autov-providers -> autov-core',
    'autov-providers -> tauri',
    'workspace dependency cycle',
    'autov-app is placed under experiments/',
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
const violations = [...validateRegistry(REGISTRY), ...validate(packages)];
if (violations.length > 0) {
  console.error('FAIL: architecture dependency violations');
  for (const violation of violations) console.error(`- ${violation}`);
  process.exit(1);
}
console.log(`dependency-check: ${packages.length} workspace packages verified`);
console.log('dependency-check: contracts/core/kernel/infra/providers boundaries passed');
