#!/usr/bin/env node
// Dependency budget and duplicate-version gate for the Windows normal trees.
//
//   node tests/security/check-dependency-budget.mjs
//   node tests/security/check-dependency-budget.mjs --self-test
//
// The baseline and duplicate allowlist live in docs/security/dependency-budget.json.
// A new third-party package above the recorded budget, an unlisted duplicate, a
// changed duplicate version set, or a stale allowlist entry fails the gate.

import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const POLICY_PATH = path.join(ROOT, 'docs', 'security', 'dependency-budget.json');

function compareText(left, right) {
  return left === right ? 0 : left < right ? -1 : 1;
}

function readPolicy() {
  const policy = JSON.parse(fs.readFileSync(POLICY_PATH, 'utf8'));
  if (policy.schema_version !== 1) throw new Error('dependency-budget schema_version must be 1');
  if (typeof policy.target !== 'string' || !policy.target) throw new Error('target is required');
  if (!policy.scopes || typeof policy.scopes !== 'object') throw new Error('scopes are required');
  for (const [name, scope] of Object.entries(policy.scopes)) {
    if (!Number.isInteger(scope.max_third_party_packages) || scope.max_third_party_packages < 0) {
      throw new Error(`${name}: max_third_party_packages must be a non-negative integer`);
    }
    if (!Array.isArray(scope.duplicates)) throw new Error(`${name}: duplicates must be an array`);
    for (const entry of scope.duplicates) {
      if (!entry || typeof entry.name !== 'string' || !entry.name) {
        throw new Error(`${name}: duplicate entry name is required`);
      }
      if (!Array.isArray(entry.versions) || entry.versions.length < 2) {
        throw new Error(`${name}: duplicate ${entry.name} must list at least two versions`);
      }
      for (const field of ['reason', 'owner', 'recheck']) {
        if (typeof entry[field] !== 'string' || !entry[field].trim()) {
          throw new Error(`${name}: duplicate ${entry.name} needs ${field}`);
        }
      }
    }
  }
  return policy;
}

function runCargo(args) {
  return execFileSync('cargo', args, {
    cwd: ROOT,
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
  });
}

function workspacePackageNames(manifestPath) {
  const args = ['metadata', '--locked', '--no-deps', '--format-version', '1'];
  if (manifestPath) args.push('--manifest-path', manifestPath);
  const metadata = JSON.parse(runCargo(args));
  const members = new Set(metadata.workspace_members);
  return new Set(
    metadata.packages
      .filter((pkg) => members.has(pkg.id))
      .map((pkg) => pkg.name),
  );
}

function treeLines(target, manifestPath) {
  const args = [
    'tree',
    '--locked',
    '--target',
    target,
    '--edges',
    'normal',
    '--prefix',
    'none',
    '--format',
    '{p}',
  ];
  if (manifestPath) {
    args.push('--manifest-path', manifestPath);
  } else {
    args.push('--workspace');
  }
  return runCargo(args).split(/\r?\n/);
}

function summarize(lines, workspaceNames) {
  const specs = new Set();
  for (const rawLine of lines) {
    const line = rawLine.replace(/\s+\(\*\)$/, '').trim();
    const match = line.match(/^([A-Za-z0-9_.-]+) v(\S+)/);
    if (!match) continue;
    specs.add(`${match[1]}@${match[2]}`);
  }
  const byName = new Map();
  let thirdParty = 0;
  for (const spec of specs) {
    const separator = spec.lastIndexOf('@');
    const name = spec.slice(0, separator);
    const version = spec.slice(separator + 1);
    if (workspaceNames.has(name)) continue;
    thirdParty += 1;
    if (!byName.has(name)) byName.set(name, []);
    byName.get(name).push(version);
  }
  const duplicates = new Map(
    [...byName.entries()]
      .filter(([, versions]) => versions.length > 1)
      .map(([name, versions]) => [name, versions.sort()])
      .sort(([leftName], [rightName]) => compareText(leftName, rightName)),
  );
  return {
    packages: specs.size,
    thirdParty,
    workspace: specs.size - thirdParty,
    duplicates,
    extraVersions: [...duplicates.values()].reduce((total, versions) => total + versions.length - 1, 0),
  };
}

function evaluate(scopeName, scope, summary) {
  const issues = [];
  if (summary.thirdParty > scope.max_third_party_packages) {
    issues.push(
      `${scopeName}: third-party packages ${summary.thirdParty} exceed budget ${scope.max_third_party_packages}; ` +
        'remove the dependency or update docs/security/dependency-budget.json with justification',
    );
  }
  const allowed = new Map(scope.duplicates.map((entry) => [entry.name, entry]));
  for (const [name, versions] of summary.duplicates) {
    const entry = allowed.get(name);
    if (!entry) {
      issues.push(
        `${scopeName}: unlisted duplicate ${name} (${versions.join(', ')}); update the dependency budget allowlist`,
      );
      continue;
    }
    const allowedVersions = [...entry.versions].sort();
    if (versions.join(', ') !== allowedVersions.join(', ')) {
      issues.push(
        `${scopeName}: duplicate versions for ${name} changed: current [${versions.join(', ')}], ` +
          `allowlist [${allowedVersions.join(', ')}]; review and update the allowlist`,
      );
    }
  }
  for (const entry of scope.duplicates) {
    if (!summary.duplicates.has(entry.name)) {
      issues.push(
        `${scopeName}: stale allowlist entry ${entry.name} (${entry.versions.join(', ')}); remove it from the budget`,
      );
    }
  }
  return issues;
}

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

function selfTest() {
  const workspace = new Set(['autov-app']);
  const summary = summarize(
    [
      'autov-app v0.1.0',
      'foo v1.0.0',
      'foo v2.0.0',
      'bar v1.0.0',
      'baz v1.0.0 (proc-macro)',
      'baz v1.0.0 (*)',
    ],
    workspace,
  );
  assert(summary.packages === 5, 'self-test: package count should deduplicate repeated lines');
  assert(summary.thirdParty === 4, 'self-test: third-party count should exclude workspace crates');
  assert(summary.duplicates.size === 1 && summary.duplicates.has('foo'), 'self-test: foo duplicate missing');
  assert(summary.extraVersions === 1, 'self-test: extra version count wrong');

  const scope = {
    max_third_party_packages: 4,
    duplicates: [
      {
        name: 'foo',
        versions: ['1.0.0', '2.0.0'],
        reason: 'test',
        owner: 'test',
        recheck: 'test',
      },
    ],
  };
  assert(evaluate('scope', scope, summary).length === 0, 'self-test: allowed duplicate should pass');

  const overBudget = evaluate('scope', { ...scope, max_third_party_packages: 3 }, summary);
  assert(overBudget.some((issue) => issue.includes('exceed budget')), 'self-test: budget failure missing');

  const unlisted = summarize(['foo v1.0.0', 'foo v2.0.0', 'qux v1.0.0', 'qux v2.0.0'], workspace);
  const unlistedIssues = evaluate('scope', scope, unlisted);
  assert(
    unlistedIssues.some((issue) => issue.includes('unlisted duplicate qux')),
    'self-test: unlisted duplicate failure missing',
  );

  const changed = summarize(['foo v1.0.0', 'foo v3.0.0', 'bar v1.0.0', 'baz v1.0.0'], workspace);
  const changedIssues = evaluate('scope', scope, changed);
  assert(
    changedIssues.some((issue) => issue.includes('duplicate versions for foo changed')),
    'self-test: changed duplicate failure missing',
  );

  const stale = summarize(['autov-app v0.1.0', 'foo v1.0.0', 'bar v1.0.0'], workspace);
  const staleIssues = evaluate('scope', scope, stale);
  assert(
    staleIssues.some((issue) => issue.includes('stale allowlist entry foo')),
    'self-test: stale allowlist failure missing',
  );

  console.log('dependency-budget self-test: duplicate detection and allowlist rules passed');
}

function main() {
  const args = process.argv.slice(2);
  const unknown = args.filter((arg) => arg !== '--self-test');
  if (unknown.length > 0) {
    console.error(`dependency-budget: unknown arguments: ${unknown.join(' ')}`);
    process.exitCode = 1;
    return;
  }
  if (args.includes('--self-test')) {
    selfTest();
    return;
  }
  const policy = readPolicy();
  const allIssues = [];
  const projectNames = new Set();
  for (const scope of Object.values(policy.scopes)) {
    for (const name of workspacePackageNames(scope.manifest_path)) projectNames.add(name);
  }
  for (const [scopeName, scope] of Object.entries(policy.scopes)) {
    const summary = summarize(treeLines(policy.target, scope.manifest_path), projectNames);
    const issues = evaluate(scopeName, scope, summary);
    allIssues.push(...issues);
    console.log(
      `dependency-budget: ${scopeName}: ${summary.packages} packages ` +
        `(${summary.thirdParty} third-party, ${summary.workspace} workspace), ` +
        `${summary.duplicates.size} duplicate names / ${summary.extraVersions} extra versions, ` +
        `budget ${scope.max_third_party_packages}`,
    );
  }
  if (allIssues.length > 0) {
    console.error('FAIL: dependency budget');
    for (const issue of allIssues) console.error(`- ${issue}`);
    process.exitCode = 1;
    return;
  }
  console.log('dependency-budget: Windows normal budgets and duplicate allowlists passed');
}

main();
