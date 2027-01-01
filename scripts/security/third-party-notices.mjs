#!/usr/bin/env node
// Generate the final third-party notice for the Windows distribution candidate
// set from locked crate sources plus recorded upstream license additions.
//
//   node scripts/security/third-party-notices.mjs --write
//   node scripts/security/third-party-notices.mjs --verify-sources
//   node scripts/security/third-party-notices.mjs --check
//
// The generator owns deployment/THIRD_PARTY_NOTICES.md and the coverage index.
// It does not modify Cargo manifests, SBOMs, or release archives.

import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { TextDecoder } from 'node:util';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const CANDIDATES =
  'reports/S1-2027-01-01-v096-windows-normal-distribution-candidates.json';
const EXCEPTIONS = 'docs/security/notice-source-exceptions.json';
const ADDITIONS = 'docs/security/notice-source-additions.json';
const COVERAGE = 'reports/S1-2027-01-01-v096-third-party-notice-coverage.json';
const NOTICES = 'deployment/THIRD_PARTY_NOTICES.md';
const MPL_LICENSE = 'deployment/licenses/MPL-2.0.txt';
const DESKTOP_MANIFEST = 'apps/desktop/src-tauri/Cargo.toml';

const LICENSE_NAME = /(license|licence|copying|copyright|notice|unlicense|gpl|lgpl)/i;
const NON_LEGAL_EXTENSION = /\.(rs|toml|json|yml|yaml|lock|py|cpp|cc|cxx|h|hpp|ts|js|mjs|cjs)$/i;

function compareText(left, right) {
  return left === right ? 0 : left < right ? -1 : 1;
}

function readJson(relative) {
  return JSON.parse(fs.readFileSync(path.join(ROOT, relative), 'utf8'));
}

function sha256Text(text) {
  return crypto.createHash('sha256').update(text, 'utf8').digest('hex');
}

function normalizeText(buffer, relative) {
  let text;
  try {
    text = new TextDecoder('utf-8', { fatal: true }).decode(buffer);
  } catch {
    throw new Error(`${relative}: license file is not valid UTF-8; add a manual exception`);
  }
  if (text.charCodeAt(0) === 0xfeff) text = text.slice(1);
  return text.replace(/\r\n?/g, '\n');
}

function isLicenseLike(name) {
  return LICENSE_NAME.test(name) && !NON_LEGAL_EXTENSION.test(name);
}

function rootLicenseFiles(directory) {
  return fs
    .readdirSync(directory, { withFileTypes: true })
    .filter((entry) => entry.isFile() && isLicenseLike(entry.name))
    .map((entry) => entry.name)
    .sort(compareText);
}

function nestedLicenseFiles(baseDirectory) {
  const found = [];
  const pending = [''];
  while (pending.length > 0) {
    const relativeDirectory = pending.pop();
    const directory = path.join(baseDirectory, relativeDirectory);
    let entries;
    try {
      entries = fs.readdirSync(directory, { withFileTypes: true });
    } catch {
      continue;
    }
    for (const entry of entries) {
      const relative = path.posix.join(relativeDirectory.replaceAll('\\', '/'), entry.name);
      if (entry.isDirectory()) {
        if (entry.name === '.git' || entry.name === 'target') continue;
        pending.push(relative);
      } else if (entry.isFile() && isLicenseLike(entry.name)) {
        found.push(relative);
      }
    }
  }
  return found.sort(compareText);
}

function loadExceptions() {
  const config = readJson(EXCEPTIONS);
  if (config.schema_version !== 1) throw new Error('notice exception config schema_version must be 1');
  if (!Array.isArray(config.exceptions)) throw new Error('notice exception config needs an exceptions array');
  const exceptions = new Map();
  for (const entry of config.exceptions) {
    for (const field of ['package', 'version', 'reason', 'owner', 'recheck']) {
      if (typeof entry?.[field] !== 'string' || !entry[field].trim()) {
        throw new Error(`notice exception needs ${field}`);
      }
    }
    const key = `${entry.package}@${entry.version}`;
    if (exceptions.has(key)) throw new Error(`duplicate notice exception ${key}`);
    exceptions.set(key, entry);
  }
  return exceptions;
}

function loadAdditions() {
  const config = readJson(ADDITIONS);
  if (config.schema_version !== 1) throw new Error('notice additions schema_version must be 1');
  if (!Array.isArray(config.additions)) throw new Error('notice additions need an additions array');
  const packageFiles = new Map();
  const entries = [];
  for (const entry of config.additions) {
    if (!Array.isArray(entry.packages) || entry.packages.length === 0) {
      throw new Error('notice addition needs a packages array');
    }
    if (!Array.isArray(entry.files) || entry.files.length === 0) {
      throw new Error('notice addition needs a files array');
    }
    for (const file of entry.files) {
      for (const field of ['path', 'source_url']) {
        if (typeof file?.[field] !== 'string' || !file[field].trim()) {
          throw new Error(`notice addition file needs ${field}`);
        }
      }
      if (!fs.existsSync(path.join(ROOT, file.path))) {
        throw new Error(`notice addition file does not exist: ${file.path}`);
      }
    }
    for (const pkg of entry.packages) {
      const existing = packageFiles.get(pkg) ?? [];
      packageFiles.set(pkg, [...existing, ...entry.files]);
    }
    entries.push(entry);
  }
  return { packageFiles, entries, retrievedAt: config.retrieved_at ?? null };
}

function loadPackages() {
  const packages = new Map();
  for (const manifest of [null, DESKTOP_MANIFEST]) {
    const args = ['metadata', '--locked', '--format-version', '1'];
    if (manifest) args.push('--manifest-path', manifest);
    const metadata = JSON.parse(
      execFileSync('cargo', args, {
        cwd: ROOT,
        encoding: 'utf8',
        maxBuffer: 64 * 1024 * 1024,
      }),
    );
    for (const pkg of metadata.packages) packages.set(`${pkg.name}@${pkg.version}`, pkg);
  }
  return packages;
}

function fenceFor(text) {
  let longest = 0;
  for (const match of text.matchAll(/`+/g)) longest = Math.max(longest, match[0].length);
  return '`'.repeat(Math.max(4, longest + 1));
}

function buildArtifacts() {
  const candidates = readJson(CANDIDATES);
  const exceptions = loadExceptions();
  const additions = loadAdditions();
  const packages = loadPackages();
  const texts = new Map();
  const components = [];
  const issues = [];

  const addFile = (component, baseDirectory, relativePath, scope, extra = {}) => {
    const fullPath =
      scope === 'fallback' || scope === 'upstream'
        ? path.join(ROOT, relativePath)
        : path.join(baseDirectory, relativePath);
    const text = normalizeText(
      fs.readFileSync(fullPath),
      `${component.name}@${component.version}:${relativePath}`,
    );
    const sha256 = sha256Text(text);
    const bytes = Buffer.byteLength(text, 'utf8');
    const normalizedPath = relativePath.replaceAll('\\', '/');
    let entry = texts.get(sha256);
    if (!entry) {
      entry = { sha256, bytes, text, basenames: new Set(), usedBy: new Set() };
      texts.set(sha256, entry);
    }
    entry.basenames.add(path.posix.basename(normalizedPath));
    entry.usedBy.add(`${component.name}@${component.version}`);
    component.files.push({ path: normalizedPath, scope, sha256, bytes, ...extra });
  };

  for (const candidate of candidates.components) {
    const id = `${candidate.name}@${candidate.version}`;
    const pkg = packages.get(id);
    if (!pkg) {
      issues.push(`${id}: package metadata not found in root/desktop cargo metadata`);
      continue;
    }
    const sourceDir = path.dirname(pkg.manifest_path);
    let rootFiles;
    try {
      rootFiles = rootLicenseFiles(sourceDir);
    } catch {
      issues.push(`${id}: crate source directory is unavailable: ${sourceDir}`);
      continue;
    }
    const nestedFiles = rootFiles.length === 0 ? nestedLicenseFiles(sourceDir) : [];
    const addedFiles = additions.packageFiles.get(id) ?? [];
    const mplFallback =
      rootFiles.length === 0 && addedFiles.length === 0 && candidate.expression_text === 'MPL-2.0';
    const exception = exceptions.get(id);
    let coverage;
    if (rootFiles.length > 0) coverage = 'root_license_files';
    else if (addedFiles.length > 0) coverage = 'upstream_added_files';
    else if (mplFallback) coverage = 'mpl_license_fallback';
    else if (exception) coverage = 'exception_pending';
    else {
      coverage = 'missing';
      issues.push(
        `${id}: no license-like file in crate package; add a source addition or documented exception`,
      );
    }
    if (exception && coverage !== 'exception_pending') {
      issues.push(`${id}: stale notice exception; the source now supplies license text or fallback`);
    }

    const component = {
      name: candidate.name,
      version: candidate.version,
      purl: candidate.purl,
      license_expressions: candidate.license_expressions,
      expression_text: candidate.expression_text,
      coverage,
      files: [],
      exception: exception
        ? { reason: exception.reason, owner: exception.owner, recheck: exception.recheck }
        : null,
    };
    for (const file of rootFiles) addFile(component, sourceDir, file, 'root');
    for (const file of nestedFiles) addFile(component, sourceDir, file, 'nested');
    for (const file of addedFiles) {
      addFile(component, null, file.path, 'upstream', {
        source_url: file.source_url,
        license: file.license ?? null,
      });
    }
    if (mplFallback) addFile(component, null, MPL_LICENSE, 'fallback');
    components.push(component);
  }

  for (const [id, files] of additions.packageFiles) {
    const component = components.find((item) => `${item.name}@${item.version}` === id);
    if (!component) {
      issues.push(`${id}: notice addition references a non-candidate package`);
      continue;
    }
    for (const file of files) {
      const normalizedPath = file.path.replaceAll('\\', '/');
      if (!component.files.some((item) => item.scope === 'upstream' && item.path === normalizedPath)) {
        issues.push(`${id}: notice addition file ${file.path} was not included`);
      }
    }
  }
  for (const [id] of exceptions) {
    const component = components.find((item) => `${item.name}@${item.version}` === id);
    if (!component) issues.push(`${id}: stale notice exception; not a current candidate`);
    else if (component.coverage !== 'exception_pending') {
      issues.push(`${id}: stale notice exception; its coverage is now ${component.coverage}`);
    }
  }

  if (issues.length > 0) {
    throw new Error(`notice source issues:\n- ${issues.join('\n- ')}`);
  }

  const textList = [...texts.values()]
    .map((entry) => ({
      sha256: entry.sha256,
      bytes: entry.bytes,
      basenames: [...entry.basenames].sort(compareText),
      used_by: [...entry.usedBy].sort(compareText),
    }))
    .sort(
      (left, right) =>
        compareText(left.basenames[0] ?? '', right.basenames[0] ?? '') ||
        compareText(left.sha256, right.sha256),
    );
  const uniqueBytes = textList.reduce((total, entry) => total + entry.bytes, 0);
  const summary = {
    candidates: components.length,
    root_license_files: components.filter((item) => item.coverage === 'root_license_files').length,
    upstream_added_files: components.filter((item) => item.coverage === 'upstream_added_files').length,
    mpl_license_fallback: components.filter((item) => item.coverage === 'mpl_license_fallback').length,
    exception_pending: components.filter((item) => item.coverage === 'exception_pending').length,
    license_file_entries: components.reduce((total, item) => total + item.files.length, 0),
    unique_text_blobs: textList.length,
    unique_text_bytes: uniqueBytes,
  };
  if (
    summary.root_license_files +
      summary.upstream_added_files +
      summary.mpl_license_fallback +
      summary.exception_pending !==
    summary.candidates
  ) {
    throw new Error('notice coverage summary does not partition the candidate set');
  }

  const notice = buildNotice(candidates, components, summary, textList, texts, additions);
  const coverage = {
    schema_version: 1,
    generated_by: 'scripts/security/third-party-notices.mjs',
    date: candidates.date ?? null,
    summary,
    legal_confirmation: 'Owner/legal confirmation recorded 2027-01-01: the project proceeds as an open-source project; this notice covers the Windows normal distribution candidate set.',
    sources: {
      candidates: CANDIDATES,
      source_exceptions: EXCEPTIONS,
      source_additions: ADDITIONS,
      notice: NOTICES,
      separate_mpl_license: MPL_LICENSE,
    },
    scope: 'Windows normal distribution-candidate components (248 candidates; current Windows release notice set)',
    artifacts: {
      notice: NOTICES,
      notice_sha256: sha256Text(notice),
      notice_bytes: Buffer.byteLength(notice, 'utf8'),
    },
    texts: textList,
    components,
  };
  return { coverage, coverageJson: `${JSON.stringify(coverage, null, 2)}\n`, notice };
}

function buildNotice(candidates, components, summary, textList, texts, additions) {
  const lines = [];
  lines.push('# Third-Party Notices');
  lines.push('');
  lines.push(
    '本文件由 `scripts/security/third-party-notices.mjs` 生成。所有者/法务于 2027-01-01 确认本项目作为开放、开源项目推进；本文件覆盖当前 Windows 分发候选的第三方组件及其许可/版权文本。',
  );
  lines.push('');
  lines.push('## Scope and provenance');
  lines.push('');
  lines.push(
    `- 覆盖范围：\`${CANDIDATES}\` 中的 ${summary.candidates} 个 Windows normal 第三方组件（根工作区与桌面壳并集）；`,
  );
  lines.push(
    '- 许可文本来源：锁定版本 crates.io 源码包内的许可/版权/NOTICE 文件；包内缺失的 6 个候选使用下方列出的上游仓库补充文本；',
  );
  lines.push('- 文本按 UTF-8（去 BOM）与 LF 规范化后按内容去重，许可文本保持上游原文（含原文中的行尾空白）；');
  lines.push('- 本项目未修改上述上游组件；');
  lines.push(
    `- 其他平台、构建/测试期或未启用特性相关组件不在本 Windows 通知范围内，仍由安全 SBOM（453 个第三方组件）与许可清单跟踪；`,
  );
  lines.push(`- MPL-2.0 的完整文本同时随发布包提供为 \`licenses/MPL-2.0.txt\`。`);
  lines.push('');
  lines.push('## Summary');
  lines.push('');
  lines.push('| Item | Count |');
  lines.push('|---|---:|');
  lines.push(`| Candidate components | ${summary.candidates} |`);
  lines.push(`| License/copyright files found in crate packages | ${summary.root_license_files} |`);
  lines.push(`| Upstream-supplied license file components | ${summary.upstream_added_files} |`);
  lines.push(`| MPL-2.0 text fallback components | ${summary.mpl_license_fallback} |`);
  lines.push(`| Components with an unresolved license source | ${summary.exception_pending} |`);
  lines.push(`| License file entries (root, nested, upstream, fallback) | ${summary.license_file_entries} |`);
  lines.push(`| Unique license/notice text blobs | ${summary.unique_text_blobs} |`);
  lines.push(`| Unique license/notice text bytes | ${summary.unique_text_bytes} |`);
  lines.push('');
  const provenance = additions.entries.flatMap((entry) =>
    entry.files.map((file) => ({
      packages: entry.packages.join(', '),
      file: path.posix.basename(file.path.replaceAll('\\', '/')),
      license: file.license ?? '',
      source: file.source_url,
    })),
  );
  if (provenance.length > 0) {
    lines.push('## Upstream-supplied license texts');
    lines.push('');
    lines.push(
      `以下文件不在对应 crates.io 包内，取自上游仓库（获取日期 ${additions.retrievedAt ?? '未记录'}）：`,
    );
    lines.push('');
    lines.push('| Packages | File | License | Source URL |');
    lines.push('|---|---|---|---|');
    for (const row of provenance) {
      lines.push(`| ${row.packages} | \`${row.file}\` | ${row.license} | ${row.source} |`);
    }
    lines.push('');
  }
  lines.push('## Component index');
  lines.push('');
  lines.push('| Crate | Version | License | License text references |');
  lines.push('|---|---:|---|---|');
  for (const component of components) {
    const refs = [...new Set(component.files.map((file) => file.sha256.slice(0, 12)))]
      .map((hash) => `\`${hash}\``)
      .join(', ');
    lines.push(
      `| ${component.name} | ${component.version} | ${component.expression_text} | ${refs} |`,
    );
  }
  lines.push('');
  lines.push('## License and notice texts');
  lines.push('');
  for (const entry of textList) {
    const short = entry.sha256.slice(0, 12);
    lines.push(`### \`${short}\` — ${entry.basenames.map((name) => `\`${name}\``).join(', ')}`);
    lines.push('');
    lines.push(
      `- Bytes: ${entry.bytes}; components: ${entry.used_by.length}; SHA-256: \`${entry.sha256}\``,
    );
    lines.push('');
    const text = texts.get(entry.sha256).text;
    const fence = fenceFor(text);
    lines.push(`${fence}text`);
    lines.push(text.endsWith('\n') ? text.slice(0, -1) : text);
    lines.push(fence);
    lines.push('');
  }
  lines.push('---');
  lines.push('');
  lines.push(
    '生成：`node scripts/security/third-party-notices.mjs --write`；校验：`--verify-sources` / `--check`。覆盖索引：`reports/S1-2027-01-01-v096-third-party-notice-coverage.json`。',
  );
  lines.push(
    '本通知覆盖当前 Windows 分发候选范围；若新增平台、依赖版本或发布组件，必须重新生成并审查声明。',
  );
  return `${lines.join('\n')}\n`;
}

function compareCandidateSets(candidates, coverage) {
  const issues = [];
  const candidateById = new Map(
    candidates.components.map((component) => [`${component.name}@${component.version}`, component]),
  );
  const coverageById = new Map(
    coverage.components.map((component) => [`${component.name}@${component.version}`, component]),
  );
  for (const id of candidateById.keys()) {
    if (!coverageById.has(id)) issues.push(`coverage is missing candidate ${id}`);
  }
  for (const id of coverageById.keys()) {
    if (!candidateById.has(id)) issues.push(`coverage has stale candidate ${id}`);
  }
  for (const [id, candidate] of candidateById) {
    const covered = coverageById.get(id);
    if (!covered) continue;
    for (const field of ['purl', 'license_expressions', 'expression_text']) {
      if (JSON.stringify(candidate[field]) !== JSON.stringify(covered[field])) {
        issues.push(`candidate ${id} field ${field} differs from committed coverage`);
      }
    }
  }
  return issues;
}

function checkLight() {
  const candidates = readJson(CANDIDATES);
  const coverage = readJson(COVERAGE);
  const exceptions = loadExceptions();
  const additions = loadAdditions();
  const issues = [];
  if (coverage.schema_version !== 1) issues.push('coverage schema_version must be 1');
  if (!Array.isArray(coverage.components)) throw new Error('coverage components array is missing');
  issues.push(...compareCandidateSets(candidates, coverage));
  if (!coverage.artifacts || coverage.artifacts.notice !== NOTICES) {
    issues.push(`coverage artifacts.notice must be ${NOTICES}`);
  }
  const noticePath = path.join(ROOT, NOTICES);
  if (!fs.existsSync(noticePath)) {
    issues.push(`${NOTICES} is missing; run node scripts/security/third-party-notices.mjs --write`);
  } else {
    const noticeText = fs.readFileSync(noticePath, 'utf8');
    if (sha256Text(noticeText) !== coverage.artifacts?.notice_sha256) {
      issues.push(`${NOTICES}: sha256 differs from coverage artifacts; regenerate the notice`);
    }
    if (Buffer.byteLength(noticeText, 'utf8') !== coverage.artifacts?.notice_bytes) {
      issues.push(`${NOTICES}: byte length differs from coverage artifacts`);
    }
  }
  const pending = coverage.components.filter((component) => component.coverage === 'exception_pending');
  const pendingKeys = new Set(pending.map((component) => `${component.name}@${component.version}`));
  for (const [id, exception] of exceptions) {
    if (!pendingKeys.has(id)) issues.push(`exception config entry ${id} is not marked exception_pending in coverage`);
    const component = coverage.components.find((item) => `${item.name}@${item.version}` === id);
    if (!component?.exception) continue;
    for (const field of ['reason', 'owner', 'recheck']) {
      if (component.exception[field] !== exception[field]) {
        issues.push(`exception ${id} field ${field} differs between config and coverage`);
      }
    }
  }
  for (const id of pendingKeys) {
    if (!exceptions.has(id)) issues.push(`coverage exception ${id} is missing from ${EXCEPTIONS}`);
  }
  for (const [id, files] of additions.packageFiles) {
    const component = coverage.components.find((item) => `${item.name}@${item.version}` === id);
    if (!component) {
      issues.push(`notice addition ${id} is not in coverage`);
      continue;
    }
    for (const file of files) {
      const normalizedPath = file.path.replaceAll('\\', '/');
      if (
        !component.files.some(
          (item) => item.scope === 'upstream' && item.path === normalizedPath,
        )
      ) {
        issues.push(`notice addition ${id} file ${file.path} is not in coverage`);
      }
    }
  }
  const textHashes = new Set((coverage.texts ?? []).map((entry) => entry.sha256));
  for (const component of coverage.components) {
    for (const file of component.files ?? []) {
      if (!textHashes.has(file.sha256)) {
        issues.push(`${component.name}@${component.version}: text ${file.sha256} is not indexed`);
      }
    }
  }
  const expectedSummary = {
    candidates: coverage.components.length,
    root_license_files: coverage.components.filter((item) => item.coverage === 'root_license_files').length,
    upstream_added_files: coverage.components.filter((item) => item.coverage === 'upstream_added_files').length,
    mpl_license_fallback: coverage.components.filter((item) => item.coverage === 'mpl_license_fallback').length,
    exception_pending: coverage.components.filter((item) => item.coverage === 'exception_pending').length,
    license_file_entries: coverage.components.reduce((total, item) => total + (item.files?.length ?? 0), 0),
    unique_text_blobs: (coverage.texts ?? []).length,
    unique_text_bytes: (coverage.texts ?? []).reduce((total, entry) => total + entry.bytes, 0),
  };
  for (const [key, value] of Object.entries(expectedSummary)) {
    if (coverage.summary?.[key] !== value) issues.push(`coverage summary ${key} is stale`);
  }
  if (issues.length > 0) {
    console.error('FAIL: third-party notice check');
    for (const issue of issues) console.error(`- ${issue}`);
    process.exitCode = 1;
    return;
  }
  console.log(
    `third-party-notices: ${coverage.summary.candidates} candidates, ` +
      `${coverage.summary.root_license_files} root license files, ` +
      `${coverage.summary.upstream_added_files} upstream additions, ` +
      `${coverage.summary.mpl_license_fallback} MPL fallback, ` +
      `${coverage.summary.exception_pending} exceptions, ` +
      `${coverage.summary.unique_text_blobs} unique texts`,
  );
}

function verifyOrWrite(write) {
  const built = buildArtifacts();
  const coveragePath = path.join(ROOT, COVERAGE);
  const noticePath = path.join(ROOT, NOTICES);
  if (write) {
    fs.writeFileSync(noticePath, built.notice);
    fs.writeFileSync(coveragePath, built.coverageJson);
    console.log(
      `third-party-notices: wrote ${NOTICES} and ${COVERAGE} ` +
        `(${built.coverage.summary.candidates} candidates, ` +
        `${built.coverage.summary.upstream_added_files} upstream additions, ` +
        `${built.coverage.summary.exception_pending} exceptions)`,
    );
    return;
  }
  const issues = [];
  for (const [relative, expected, actualPath] of [
    [NOTICES, built.notice, noticePath],
    [COVERAGE, built.coverageJson, coveragePath],
  ]) {
    const actual = fs.existsSync(actualPath) ? fs.readFileSync(actualPath, 'utf8') : null;
    if (actual !== expected) {
      issues.push(`${relative}: stale or missing; run node scripts/security/third-party-notices.mjs --write`);
    }
  }
  if (issues.length > 0) {
    console.error('FAIL: third-party notice sources');
    for (const issue of issues) console.error(`- ${issue}`);
    process.exitCode = 1;
    return;
  }
  console.log('third-party-notices: sources and committed notice/coverage are current');
}

function main() {
  const args = process.argv.slice(2);
  const unknown = args.filter((arg) => !['--write', '--check', '--verify-sources'].includes(arg));
  if (unknown.length > 0) {
    console.error(`third-party-notices: unknown arguments: ${unknown.join(' ')}`);
    process.exitCode = 1;
    return;
  }
  const write = args.includes('--write');
  const verifySources = args.includes('--verify-sources');
  if (write && verifySources) {
    console.error('third-party-notices: use either --write or --verify-sources');
    process.exitCode = 1;
    return;
  }
  try {
    if (write || verifySources) verifyOrWrite(write);
    else checkLight();
  } catch (error) {
    console.error(`third-party-notices: ${error.message}`);
    process.exitCode = 1;
  }
}

main();
