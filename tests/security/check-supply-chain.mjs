#!/usr/bin/env node
// License/SBOM and dependency-policy checks for the locked workspace graph.
//
//   node tests/security/check-supply-chain.mjs
//   node tests/security/check-supply-chain.mjs --write-sbom
//   node tests/security/check-supply-chain.mjs --self-test
//   node tests/security/check-supply-chain.mjs --manifest-path apps/desktop/src-tauri/Cargo.toml --sbom reports/sbom-desktop.cdx.json --write-sbom --write-sbom-with-issues

import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const POLICY_PATH = path.join(ROOT, 'docs', 'security', 'supply-chain-policy.json');

function readRelative(relative) {
  return fs.readFileSync(path.join(ROOT, relative), 'utf8');
}

function tokenizeLicense(expression) {
  const normalized = expression.replaceAll('/', ' OR ');
  const tokens = [];
  let index = 0;
  while (index < normalized.length) {
    const character = normalized[index];
    if (/\s/.test(character)) {
      index += 1;
      continue;
    }
    if (character === '(' || character === ')') {
      tokens.push(character);
      index += 1;
      continue;
    }
    const identifier = normalized
      .slice(index)
      .match(/^[A-Za-z0-9][A-Za-z0-9.+-]*/);
    if (!identifier) throw new Error(`invalid license token at ${character}`);
    tokens.push(identifier[0]);
    index += identifier[0].length;
  }
  return tokens;
}

function licenseAllowed(expression, allowedLicenses) {
  const allowed = new Set(allowedLicenses);
  const tokens = tokenizeLicense(expression);
  let cursor = 0;
  const peek = () => tokens[cursor];
  const consume = (expected) => {
    const token = tokens[cursor];
    if (token !== expected) throw new Error(`expected ${expected}, got ${token}`);
    cursor += 1;
  };
  const operator = (name) => {
    if (tokens[cursor] !== name) return false;
    cursor += 1;
    return true;
  };
  let parseOr;
  let parseAnd;
  let parseWith;
  parseWith = () => {
    if (peek() === '(') {
      consume('(');
      const value = parseOr();
      consume(')');
      return value;
    }
    const base = peek();
    if (!base || base === ')' || base === 'OR' || base === 'AND' || base === 'WITH') {
      throw new Error('missing license identifier');
    }
    cursor += 1;
    let term = base;
    if (operator('WITH')) {
      const exception = peek();
      if (!exception || exception === ')' || exception === 'OR' || exception === 'AND') {
        throw new Error('missing license exception after WITH');
      }
      cursor += 1;
      term = `${term} WITH ${exception}`;
    }
    return allowed.has(term);
  };
  parseAnd = () => {
    let value = parseWith();
    while (operator('AND')) value = parseWith() && value;
    return value;
  };
  parseOr = () => {
    let value = parseAnd();
    while (operator('OR')) value = parseAnd() || value;
    return value;
  };
  const value = parseOr();
  if (cursor !== tokens.length) throw new Error('unconsumed license tokens');
  return value;
}

function loadPolicy() {
  const policy = JSON.parse(fs.readFileSync(POLICY_PATH, 'utf8'));
  if (policy.schema_version !== 1) throw new Error('supply-chain policy schema_version must be 1');
  if (!Array.isArray(policy.allowed_licenses) || policy.allowed_licenses.length === 0) {
    throw new Error('allowed_licenses must be a non-empty array');
  }
  if (!Array.isArray(policy.license_exceptions)) {
    throw new Error('license_exceptions must be an array');
  }
  if (!policy.sbom_path) throw new Error('sbom_path is required');
  return policy;
}

function option(name) {
  const index = process.argv.indexOf(name);
  return index >= 0 && index + 1 < process.argv.length ? process.argv[index + 1] : null;
}

function metadata(manifestPath = null) {
  const cargoArgs = ['metadata', '--locked', '--format-version', '1'];
  if (manifestPath) cargoArgs.push('--manifest-path', manifestPath);
  return JSON.parse(
    execFileSync(
      'cargo',
      cargoArgs,
      { cwd: ROOT, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 },
    ),
  );
}

function normalizedLicense(license) {
  return license.replaceAll('/', ' OR ').replace(/\s+/g, ' ').trim();
}

function licenseIssues(packages, policy) {
  const issues = [];
  const exceptions = new Map(
    (policy.license_exceptions ?? []).map((entry) => [`${entry.package}@${entry.version}`, entry]),
  );
  for (const pkg of packages) {
    const identity = `${pkg.name}@${pkg.version}`;
    if (!pkg.license || String(pkg.license).trim() === '') {
      issues.push(`${identity}: package has no declared license`);
      continue;
    }
    try {
      if (licenseAllowed(pkg.license, policy.allowed_licenses)) continue;
    } catch (error) {
      issues.push(`${identity}: invalid SPDX license expression ${pkg.license}: ${error.message}`);
      continue;
    }
    if (exceptions.has(identity)) continue;
    issues.push(`${identity}: license ${pkg.license} is not allowed by supply-chain policy`);
  }
  for (const [identity, entry] of exceptions) {
    if (!entry.reason || !entry.owner || !entry.reviewed_at) {
      issues.push(`${identity}: license exception needs reason/owner/reviewed_at`);
    }
  }
  return issues;
}

function workspaceVersion() {
  const manifest = readRelative('Cargo.toml');
  const section = manifest.match(/\[workspace\.package\]([\s\S]*?)(?:\n\[|$)/);
  const version = section?.[1].match(/version\s*=\s*"([^"]+)"/);
  return version?.[1] ?? '0.0.0';
}

function buildSbom(packages) {
  const components = packages
    .map((pkg) => ({
      type: 'library',
      'bom-ref': `pkg:cargo/${pkg.name}@${pkg.version}`,
      name: pkg.name,
      version: pkg.version,
      purl: `pkg:cargo/${pkg.name}@${pkg.version}`,
      licenses: [{ expression: normalizedLicense(pkg.license ?? 'NOASSERTION') }],
    }))
    .sort((left, right) =>
      left.name === right.name
        ? left.version.localeCompare(right.version)
        : left.name.localeCompare(right.name),
    );
  return {
    bomFormat: 'CycloneDX',
    specVersion: '1.5',
    version: 1,
    metadata: {
      tools: [
        {
          vendor: 'autov',
          name: 'tests/security/check-supply-chain.mjs',
          version: '1',
        },
      ],
      component: {
        type: 'application',
        name: 'autov',
        version: workspaceVersion(),
      },
    },
    components,
  };
}

function selfTest() {
  const allowed = ['MIT', 'Apache-2.0', 'Apache-2.0 WITH LLVM-exception', 'Unicode-3.0'];
  const good = [
    'MIT OR Apache-2.0',
    'MIT/Apache-2.0',
    'Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT',
    '(MIT OR Apache-2.0) AND Unicode-3.0',
  ];
  for (const expression of good) {
    if (!licenseAllowed(expression, allowed)) {
      throw new Error(`license self-test rejected allowed expression: ${expression}`);
    }
  }
  for (const expression of ['GPL-3.0-only', 'MIT AND GPL-3.0-only', 'LicenseRef-Private']) {
    if (licenseAllowed(expression, allowed)) {
      throw new Error(`license self-test accepted disallowed expression: ${expression}`);
    }
  }
  const issues = licenseIssues(
    [
      { name: 'good', version: '1.0.0', license: good[0] },
      { name: 'bad', version: '1.0.0', license: 'GPL-3.0-only' },
    ],
    { allowed_licenses: allowed, license_exceptions: [] },
  );
  if (!issues.some((issue) => issue.includes('bad@1.0.0'))) {
    throw new Error('supply-chain self-test failed to reject a disallowed license');
  }
  console.log('supply-chain self-test: SPDX expressions and disallowed-license fixture passed');
}

function main() {
  const policy = loadPolicy();
  if (process.argv.includes('--self-test')) {
    selfTest();
    return;
  }
  const manifestPath = option('--manifest-path');
  const graph = metadata(manifestPath);
  const packages = graph.packages ?? [];
  const issues = licenseIssues(packages, policy);
  const sbom = `${JSON.stringify(buildSbom(packages), null, 2)}\n`;
  const sbomRelative = option('--sbom') ?? policy.sbom_path;
  const sbomPath = path.join(ROOT, sbomRelative);
  if (process.argv.includes('--write-sbom')) {
    if (issues.length > 0 && !process.argv.includes('--write-sbom-with-issues')) {
      console.error('supply-chain check has license issues; SBOM not written');
      for (const issue of issues) console.error(`- ${issue}`);
      process.exitCode = 1;
      return;
    }
    fs.mkdirSync(path.dirname(sbomPath), { recursive: true });
    fs.writeFileSync(sbomPath, sbom);
    console.log(`supply-chain: wrote SBOM for ${packages.length} packages to ${sbomRelative}`);
    if (issues.length > 0) {
      console.error('FAIL: supply-chain policy (SBOM written as audit evidence)');
      for (const issue of issues) console.error(`- ${issue}`);
      process.exitCode = 1;
    }
    return;
  }
  const existing = fs.existsSync(sbomPath) ? fs.readFileSync(sbomPath, 'utf8') : null;
  if (existing !== sbom) {
    issues.push(
      `${sbomRelative}: SBOM is missing or stale; run node tests/security/check-supply-chain.mjs --write-sbom`,
    );
  }
  if (issues.length > 0) {
    console.error('FAIL: supply-chain policy');
    for (const issue of issues) console.error(`- ${issue}`);
    process.exitCode = 1;
    return;
  }
  console.log(
    `supply-chain: ${packages.length} packages, licenses allowed and SBOM current`,
  );
}

main();
