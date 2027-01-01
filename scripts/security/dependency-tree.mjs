// Shared dependency-tree helpers for the dependency budget and the Windows
// distribution-candidate view. Both operate on Cargo's normal-edge package
// graph for one target; see docs/security/dependency-budget.json for the scopes.
//
//   scripts/security/dependency-tree.mjs is not executed directly.

import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

export const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');

export function compareText(left, right) {
  return left === right ? 0 : left < right ? -1 : 1;
}

export function runCargo(args) {
  return execFileSync('cargo', args, {
    cwd: ROOT,
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
  });
}

export function workspacePackageNames(manifestPath) {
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

export function treeLines(target, manifestPath) {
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

export function summarize(lines, workspaceNames) {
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
    extraVersions: [...duplicates.values()].reduce(
      (total, versions) => total + versions.length - 1,
      0,
    ),
    specs: [...specs].sort(compareText),
  };
}
