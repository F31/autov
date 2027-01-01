#!/usr/bin/env node
// Generate a review draft of third-party license texts from the locked crate
// sources for the Windows normal distribution candidates.
//
//   node scripts/security/third-party-notices.mjs --write
//   node scripts/security/third-party-notices.mjs --verify-sources
//   node scripts/security/third-party-notices.mjs --check
//
// The draft is engineering preparation, not a legal determination. It never
// modifies deployment/THIRD_PARTY_NOTICES.md or the release package.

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
const COVERAGE =
  'reports/S1-2027-01-01-v096-third-party-notice-coverage.json';
const DRAFT =
  'reports/S1-2027-01-01-v096-third-party-notices-draft.md';
const MPL_LICENSE = 'deployment/licenses/MPL-2.0.txt';
const EXISTING_NOTICES = 'deployment/THIRD_PARTY_NOTICES.md';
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
    for (const pkg of metadata.packages) {
      packages.set(`${pkg.name}@${pkg.version}`, pkg);
    }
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
  const packages = loadPackages();
  const texts = new Map();
  const components = [];
  const issues = [];

  const addFile = (component, baseDirectory, relativePath, scope) => {
    const fullPath =
      scope === 'fallback' ? path.join(ROOT, relativePath) : path.join(baseDirectory, relativePath);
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
    component.files.push({ path: normalizedPath, scope, sha256, bytes });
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
    const mplFallback = rootFiles.length === 0 && candidate.expression_text === 'MPL-2.0';
    const exception = exceptions.get(id);
    let coverage;
    if (rootFiles.length > 0) coverage = 'root_license_files';
    else if (mplFallback) coverage = 'mpl_license_fallback';
    else if (exception) coverage = 'exception_pending';
    else {
      coverage = 'missing';
      issues.push(
        `${id}: no license-like file in crate package; add a documented exception or obtain upstream text`,
      );
    }
    if (exception && coverage !== 'exception_pending') {
      issues.push(`${id}: stale notice exception; the source now supplies license text or MPL fallback`);
    }

    const component = {
      name: candidate.name,
      version: candidate.version,
      purl: candidate.purl,
      license_expressions: candidate.license_expressions,
      expression_text: candidate.expression_text,
      listed_in_existing_notices: Boolean(candidate.listed_in_notices),
      coverage,
      files: [],
      exception: exception
        ? { reason: exception.reason, owner: exception.owner, recheck: exception.recheck }
        : null,
    };
    for (const file of rootFiles) addFile(component, sourceDir, file, 'root');
    for (const file of nestedFiles) addFile(component, sourceDir, file, 'nested');
    if (mplFallback) addFile(component, null, MPL_LICENSE, 'fallback');
    components.push(component);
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
    mpl_license_fallback: components.filter((item) => item.coverage === 'mpl_license_fallback').length,
    exception_pending: components.filter((item) => item.coverage === 'exception_pending').length,
    license_file_entries: components.reduce((total, item) => total + item.files.length, 0),
    unique_text_blobs: textList.length,
    unique_text_bytes: uniqueBytes,
    existing_notices_listed_candidates: components.filter((item) => item.listed_in_existing_notices).length,
  };
  if (
    summary.root_license_files + summary.mpl_license_fallback + summary.exception_pending !==
    summary.candidates
  ) {
    throw new Error('notice coverage summary does not partition the candidate set');
  }

  const draft = buildDraft(candidates, components, summary, textList, texts);
  const coverage = {
    schema_version: 1,
    generated_by: 'scripts/security/third-party-notices.mjs',
    date: candidates.date ?? null,
    sources: {
      candidates: CANDIDATES,
      source_exceptions: EXCEPTIONS,
      existing_notices: EXISTING_NOTICES,
    },
    scope: 'Windows normal distribution-candidate components (248 candidates; engineering draft)',
    disclaimer: 'Engineering license-text draft for review, not legal advice or an approved notice. Legal must decide the final scope and resolve source exceptions.',
    summary,
    artifacts: {
      draft: DRAFT,
      draft_sha256: sha256Text(draft),
      draft_bytes: Buffer.byteLength(draft, 'utf8'),
    },
    texts: textList,
    components,
  };
  return { coverage, coverageJson: `${JSON.stringify(coverage, null, 2)}\n`, draft };
}

function buildDraft(candidates, components, summary, textList, texts) {
  const lines = [];
  lines.push('# 第三方许可声明草案（Windows 分发候选集）— DRAFT');
  lines.push('');
  lines.push(
    '> 本文件由 `scripts/security/third-party-notices.mjs` 生成，是工程草案，**不是**所有者/法务批准的最终声明。' +
      '最终范围与文本以法务确认为准；本生成器不修改 `deployment/THIRD_PARTY_NOTICES.md`。',
  );
  lines.push('');
  lines.push('## 口径');
  lines.push('');
  lines.push(
    `- 候选范围：\`${CANDIDATES}\` 中的 ${summary.candidates} 个 Windows normal 第三方组件（根与桌面并集）；`,
  );
  lines.push(
    '- 文本来源：锁定版本 crates.io 源码包中文件名匹配许可/版权/NOTICE 的文件；按 UTF-8（去除 BOM）与 LF 规范化后去重；',
  );
  lines.push(
    '- 本草案只整理上游文件，不判断法律充分性，也不补写缺失的版权声明；',
  );
  lines.push(
    `- 现有 \`${EXISTING_NOTICES}\` 仍只列 MPL-2.0 组件，本草案不修改它；`,
  );
  lines.push(
    `- 尚缺自身许可文本的候选见下节；\`selectors\` 使用 \`${MPL_LICENSE}\` 作为 MPL 文本替代，仍需法务确认。`,
  );
  lines.push('');
  lines.push('## 汇总');
  lines.push('');
  lines.push('| 项 | 数量 |');
  lines.push('|---|---:|');
  lines.push(`| 候选组件 | ${summary.candidates} |`);
  lines.push(`| 包内找到许可/版权文件 | ${summary.root_license_files} |`);
  lines.push(`| 使用现有 MPL 文本替代 | ${summary.mpl_license_fallback} |`);
  lines.push(`| 缺少自身许可文本、待上游补取 | ${summary.exception_pending} |`);
  lines.push(`| 许可文件条目（含嵌套/替代） | ${summary.license_file_entries} |`);
  lines.push(`| 去重后的唯一文本块 | ${summary.unique_text_blobs} |`);
  lines.push(`| 去重后的文本字节数 | ${summary.unique_text_bytes} |`);
  lines.push(`| 已在 THIRD_PARTY_NOTICES.md 列出的候选 | ${summary.existing_notices_listed_candidates} |`);
  lines.push('');
  const pending = components.filter((item) => item.coverage === 'exception_pending');
  lines.push('## 待补上游许可文本的候选');
  lines.push('');
  if (pending.length === 0) {
    lines.push('无。');
  } else {
    for (const component of pending) {
      lines.push(
        `- \`${component.name}@${component.version}\` — \`${component.expression_text}\` — ${component.exception.reason}`,
      );
    }
  }
  lines.push('');
  lines.push('## 组件索引');
  lines.push('');
  for (const component of components) {
    const refs = [...new Set(component.files.map((file) => file.sha256.slice(0, 12)))]
      .map((hash) => `\`${hash}\``)
      .join('、');
    const existing = component.listed_in_existing_notices ? '；已在现有 notices 列出' : '';
    lines.push(
      `- \`${component.name}@${component.version}\` — \`${component.expression_text}\` — ` +
        `${refs || '无已收集文本'}（${component.coverage}${existing}）`,
    );
  }
  lines.push('');
  lines.push('## 唯一许可与版权文本');
  lines.push('');
  for (const entry of textList) {
    const short = entry.sha256.slice(0, 12);
    lines.push(`### \`${short}\` — ${entry.basenames.map((name) => `\`${name}\``).join('、')}`);
    lines.push('');
    lines.push(
      `- 字节数：${entry.bytes}；引用组件数：${entry.used_by.length}；内容 SHA-256：\`${entry.sha256}\``,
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
  lines.push('生成/校验：`node scripts/security/third-party-notices.mjs --write` / `--verify-sources` / `--check`。');
  lines.push('本草案未获法务批准，不作为对外发布声明；最终 `THIRD_PARTY_NOTICES.md` 由所有者/法务确认后另行生成。');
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
  const issues = [];
  if (coverage.schema_version !== 1) issues.push('coverage schema_version must be 1');
  if (!Array.isArray(coverage.components)) {
    throw new Error('coverage components array is missing');
  }
  issues.push(...compareCandidateSets(candidates, coverage));
  if (!coverage.artifacts || coverage.artifacts.draft !== DRAFT) {
    issues.push(`coverage artifacts.draft must be ${DRAFT}`);
  }
  const draftPath = path.join(ROOT, DRAFT);
  if (!fs.existsSync(draftPath)) {
    issues.push(`${DRAFT} is missing; run node scripts/security/third-party-notices.mjs --write`);
  } else {
    const draftText = fs.readFileSync(draftPath, 'utf8');
    if (sha256Text(draftText) !== coverage.artifacts?.draft_sha256) {
      issues.push(`${DRAFT}: sha256 differs from coverage artifacts; regenerate the draft`);
    }
    if (Buffer.byteLength(draftText, 'utf8') !== coverage.artifacts?.draft_bytes) {
      issues.push(`${DRAFT}: byte length differs from coverage artifacts`);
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
    mpl_license_fallback: coverage.components.filter((item) => item.coverage === 'mpl_license_fallback').length,
    exception_pending: coverage.components.filter((item) => item.coverage === 'exception_pending').length,
    license_file_entries: coverage.components.reduce((total, item) => total + (item.files?.length ?? 0), 0),
    unique_text_blobs: (coverage.texts ?? []).length,
    unique_text_bytes: (coverage.texts ?? []).reduce((total, entry) => total + entry.bytes, 0),
    existing_notices_listed_candidates: coverage.components.filter((item) => item.listed_in_existing_notices).length,
  };
  for (const [key, value] of Object.entries(expectedSummary)) {
    if (coverage.summary?.[key] !== value) issues.push(`coverage summary ${key} is stale`);
  }
  if (issues.length > 0) {
    console.error('FAIL: third-party notice draft check');
    for (const issue of issues) console.error(`- ${issue}`);
    process.exitCode = 1;
    return;
  }
  console.log(
    `third-party-notices: ${coverage.summary.candidates} candidates, ` +
      `${coverage.summary.root_license_files} root license files, ` +
      `${coverage.summary.mpl_license_fallback} MPL fallback, ` +
      `${coverage.summary.exception_pending} exceptions, ` +
      `${coverage.summary.unique_text_blobs} unique texts`,
  );
}

function verifyOrWrite(write) {
  const built = buildArtifacts();
  const coveragePath = path.join(ROOT, COVERAGE);
  const draftPath = path.join(ROOT, DRAFT);
  if (write) {
    fs.writeFileSync(coveragePath, built.coverageJson);
    fs.writeFileSync(draftPath, built.draft);
    console.log(
      `third-party-notices: wrote ${COVERAGE} and ${DRAFT} ` +
        `(${built.coverage.summary.candidates} candidates, ` +
        `${built.coverage.summary.exception_pending} exceptions)`,
    );
    return;
  }
  const issues = [];
  for (const [relative, expected, actualPath] of [
    [COVERAGE, built.coverageJson, coveragePath],
    [DRAFT, built.draft, draftPath],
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
  console.log('third-party-notices: sources and committed draft/coverage are current');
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
