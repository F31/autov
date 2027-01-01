#!/usr/bin/env node
// Canonical third-party component inventory derived from the two CycloneDX SBOMs.
//
//   node scripts/security/component-inventory.mjs --check
//   node scripts/security/component-inventory.mjs --write
//
// The inventory is a view over reports/sbom.cdx.json and
// reports/sbom-desktop.cdx.json. It does not generate the SBOMs themselves and
// does not edit deployment/THIRD_PARTY_NOTICES.md.

import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const ROOT_SOURCE = 'reports/sbom.cdx.json';
const DESKTOP_SOURCE = 'reports/sbom-desktop.cdx.json';
const DESKTOP_MANIFEST = 'apps/desktop/src-tauri/Cargo.toml';
const NOTICES = 'deployment/THIRD_PARTY_NOTICES.md';
const INVENTORY_JSON =
  'reports/S1-2027-01-01-v096-security-12.4-third-party-license-inventory.json';
const INVENTORY_MD =
  'reports/S1-2027-01-01-v096-security-12.4-third-party-license-inventory.md';

function compareText(left, right) {
  return left === right ? 0 : left < right ? -1 : 1;
}

function compareIdentity(left, right) {
  return compareText(left.name, right.name) || compareText(left.version, right.version);
}

function identity(component) {
  return `${component.name}@${component.version}`;
}

function readText(relative) {
  return fs.readFileSync(path.join(ROOT, relative), 'utf8');
}

function readJson(relative) {
  return JSON.parse(readText(relative));
}

function workspacePackageNames(manifestPath) {
  const args = ['metadata', '--locked', '--no-deps', '--format-version', '1'];
  if (manifestPath) args.push('--manifest-path', manifestPath);
  const metadata = JSON.parse(
    execFileSync('cargo', args, {
      cwd: ROOT,
      encoding: 'utf8',
      maxBuffer: 64 * 1024 * 1024,
    }),
  );
  const members = new Set(metadata.workspace_members);
  return metadata.packages
    .filter((pkg) => members.has(pkg.id))
    .map((pkg) => pkg.name);
}

function listedNoticeIdentities() {
  const listed = new Set();
  let inTable = false;
  for (const line of readText(NOTICES).split(/\r?\n/)) {
    if (!line.startsWith('|')) {
      inTable = false;
      continue;
    }
    const cells = line
      .split('|')
      .slice(1, -1)
      .map((cell) => cell.trim());
    if (cells.length < 4) continue;
    if (cells[0] === 'Crate' && cells[1] === 'Version') {
      inTable = true;
      continue;
    }
    if (!inTable || /^:?-+:?$/.test(cells[1])) continue;
    const name = cells[0].replaceAll('`', '');
    const version = cells[1].replaceAll('`', '');
    listed.add(`${name}@${version}`);
  }
  return listed;
}

function licenseExpressions(component) {
  const expressions = (component.licenses ?? []).map((item) => {
    if (item.expression) return item.expression;
    if (item.license) return item.license.id ?? item.license.name ?? 'NOASSERTION';
    return 'NOASSERTION';
  });
  return expressions.length > 0 ? expressions : ['NOASSERTION'];
}

function loadSbom(relative, label) {
  const sbom = readJson(relative);
  if (!Array.isArray(sbom.components)) {
    throw new Error(`${relative}: components array is required`);
  }
  const byId = new Map();
  for (const component of sbom.components) {
    if (!component || typeof component.name !== 'string' || typeof component.version !== 'string') {
      throw new Error(`${relative}: component name/version is required`);
    }
    const id = component['bom-ref'] ?? component.purl;
    const expectedId = `pkg:cargo/${component.name}@${component.version}`;
    if (!id) throw new Error(`${relative}: ${identity(component)} has no bom-ref or purl`);
    if (component['bom-ref'] && component.purl && component['bom-ref'] !== component.purl) {
      throw new Error(
        `${relative}: ${identity(component)} bom-ref and purl differ (${component['bom-ref']} != ${component.purl})`,
      );
    }
    if (id !== expectedId) {
      throw new Error(`${relative}: ${identity(component)} identity is ${id}, expected ${expectedId}`);
    }
    if (byId.has(id)) {
      throw new Error(`${relative}: duplicate bom-ref ${id}`);
    }
    const expressions = licenseExpressions(component);
    byId.set(id, {
      id,
      name: component.name,
      version: component.version,
      purl: component.purl ?? id,
      expressions,
      expressionText: expressions.join(' ; '),
      source: label,
    });
  }
  return byId;
}

function buildInventory() {
  const rootSbom = loadSbom(ROOT_SOURCE, 'root');
  const desktopSbom = loadSbom(DESKTOP_SOURCE, 'desktop');
  const excluded = [
    ...new Set([
      ...workspacePackageNames(null),
      ...workspacePackageNames(DESKTOP_MANIFEST),
    ]),
  ].sort(compareText);
  const excludedSet = new Set(excluded);
  const listed = listedNoticeIdentities();
  const merged = new Map();

  for (const [sbom, label] of [
    [rootSbom, 'root'],
    [desktopSbom, 'desktop'],
  ]) {
    for (const [id, entry] of sbom) {
      const existing = merged.get(id);
      if (!existing) {
        merged.set(id, {
          ...entry,
          inRoot: label === 'root',
          inDesktop: label === 'desktop',
        });
        continue;
      }
      if (existing.name !== entry.name || existing.version !== entry.version) {
        throw new Error(`${id}: component metadata differs between root and desktop SBOMs`);
      }
      if (existing.expressionText !== entry.expressionText) {
        throw new Error(
          `${id}: license expression differs between SBOMs (${existing.expressionText} != ${entry.expressionText})`,
        );
      }
      existing.inRoot ||= label === 'root';
      existing.inDesktop ||= label === 'desktop';
    }
  }

  const components = [...merged.values()]
    .filter((entry) => !excludedSet.has(entry.name))
    .map((entry) => {
      const expressionText = entry.expressionText;
      const isListed = listed.has(identity(entry));
      return {
        name: entry.name,
        version: entry.version,
        license_expressions: entry.expressions,
        expression_text: expressionText,
        purl: entry.purl,
        bom_ref: entry.id,
        in_root_sbom: entry.inRoot,
        in_desktop_sbom: entry.inDesktop,
        root_only: entry.inRoot && !entry.inDesktop,
        notice_status: isListed
          ? `listed ${expressionText} component in THIRD_PARTY_NOTICES.md`
          : 'missing full third-party notice text',
      };
    })
    .sort(compareIdentity);

  const byExpression = new Map();
  for (const component of components) {
    const key = component.expression_text;
    if (!byExpression.has(key)) byExpression.set(key, []);
    byExpression.get(key).push(identity(component));
  }
  const licenseGroups = [...byExpression.entries()]
    .map(([expression, items]) => ({
      expression,
      component_count: items.length,
      components: items,
    }))
    .sort(
      (left, right) =>
        right.component_count - left.component_count ||
        compareText(left.expression, right.expression),
    );

  const listedMpl = components.filter(
    (component) =>
      component.notice_status.startsWith('listed ') &&
      component.license_expressions.includes('MPL-2.0'),
  ).length;
  const listedCount = components.filter((component) =>
    component.notice_status.startsWith('listed '),
  ).length;
  const missingNotices = components.filter(
    (component) => !listed.has(identity(component)),
  ).length;

  const inventory = {
    schema_version: 1,
    sources: [ROOT_SOURCE, DESKTOP_SOURCE],
    workspace_owned_crates_excluded: excluded,
    summary: {
      unique_third_party_components: components.length,
      root_sbom_third_party_components: components.filter((c) => c.in_root_sbom).length,
      desktop_sbom_third_party_components: components.filter((c) => c.in_desktop_sbom).length,
      root_only_third_party_components: components.filter((c) => c.root_only).length,
      components_listed_in_notices: listedCount,
      mpl_listed_components: listedMpl,
      components_without_full_third_party_notice_text: missingNotices,
    },
    license_groups: licenseGroups,
    components,
  };

  validateInventory(inventory, listed);
  return inventory;
}

function validateInventory(inventory, listed) {
  const components = inventory.components;
  const ids = new Set(components.map((component) => component.bom_ref));
  if (ids.size !== components.length) throw new Error('inventory contains duplicate bom-ref entries');
  const summary = inventory.summary;
  if (summary.unique_third_party_components !== components.length) {
    throw new Error('inventory unique component count does not match components array');
  }
  if (summary.root_only_third_party_components !== components.filter((c) => c.root_only).length) {
    throw new Error('inventory root-only count does not match components');
  }
  const groupTotal = inventory.license_groups.reduce((total, group) => total + group.component_count, 0);
  if (groupTotal !== components.length) {
    throw new Error(`license groups cover ${groupTotal} components, expected ${components.length}`);
  }
  const missing = components.filter((component) => !listed.has(identity(component))).length;
  if (summary.components_without_full_third_party_notice_text !== missing) {
    throw new Error('inventory missing-notice count does not match listed components');
  }
  const listedCount = components.filter((component) =>
    component.notice_status.startsWith('listed '),
  ).length;
  if (listedCount + missing !== components.length) {
    throw new Error('inventory listed/missing partition is incomplete');
  }
  if (summary.components_listed_in_notices !== listedCount) {
    throw new Error('inventory listed-notice count does not match components');
  }
}

function codeList(items) {
  return items.length > 0 ? items.map((item) => `\`${item}\``).join('、') : '无';
}

function buildMarkdown(inventory) {
  const groups = new Map(inventory.license_groups.map((group) => [group.expression, group]));
  const items = (expression) => groups.get(expression)?.components ?? [];
  const count = (expression) => items(expression).length;
  const rootOnly = new Set(
    inventory.components
      .filter((component) => component.root_only)
      .map(identity),
  );
  const summary = inventory.summary;
  const excluded = inventory.workspace_owned_crates_excluded;
  const nonMpl = inventory.license_groups.filter((group) => group.expression !== 'MPL-2.0');
  const nonMplCount = nonMpl.reduce((total, group) => total + group.component_count, 0);
  const lines = [];

  lines.push('# 12.4 第三方组件版权/许可清单（完整 SBOM 与通知覆盖）');
  lines.push('');
  lines.push('## 口径');
  lines.push('');
  lines.push(`- 数据源：\`${ROOT_SOURCE}\`（根）与 \`${DESKTOP_SOURCE}\`（桌面）；`);
  lines.push(
    `- 按组件名+版本去重，并排除 ${excluded.length} 个项目自有 crate：${codeList(excluded)}；`,
  );
  lines.push('- 许可证表达式原样取自 SBOM；`OR` 是备选路径，不等于已选定其中任一项；');
  lines.push(
    '- 本清单盘点完整 SBOM 第三方组件，并按 `deployment/THIRD_PARTY_NOTICES.md` 的组件表核对当前 Windows 分发通知覆盖；不替代所有者/法务评审。',
  );
  lines.push('');
  lines.push('## 汇总');
  lines.push('');
  lines.push('| 项 | 数量 |');
  lines.push('|---|---:|');
  lines.push(`| 第三方组件（根+桌面去重） | ${summary.unique_third_party_components} |`);
  lines.push(`| 根 SBOM 第三方组件 | ${summary.root_sbom_third_party_components} |`);
  lines.push(`| 桌面 SBOM 第三方组件 | ${summary.desktop_sbom_third_party_components} |`);
  lines.push(`| 仅根 SBOM 出现的第三方组件 | ${summary.root_only_third_party_components} |`);
  lines.push(
    `| 已在 THIRD_PARTY_NOTICES.md 列出的第三方组件 | ${summary.components_listed_in_notices} |`,
  );
  lines.push(
    `| 已在 THIRD_PARTY_NOTICES.md 列出的 MPL-2.0 组件 | ${summary.mpl_listed_components} |`,
  );
  lines.push(
    `| 尚无完整第三方版权/许可文本的组件 | ${summary.components_without_full_third_party_notice_text} |`,
  );
  lines.push('');
  const rootOnlyItems = inventory.components
    .filter((component) => component.root_only)
    .map(identity);
  lines.push(`仅根 SBOM 出现的第三方组件：${codeList(rootOnlyItems)}。`);
  lines.push('');
  lines.push('## 按许可证表达式分组');
  lines.push('');
  lines.push('| 数量 | 许可证表达式 | 组件示例（完整名单见 JSON） |');
  lines.push('|---:|---|---|');
  for (const group of inventory.license_groups) {
    const shown = group.components
      .slice(0, 5)
      .map((item) => `\`${item}\``)
      .join('、');
    const suffix = group.component_count > 5 ? ` 等 ${group.component_count} 项` : '';
    lines.push(`| ${group.component_count} | \`${group.expression}\` | ${shown}${suffix} |`);
  }
  lines.push('');
  lines.push('## 需要特别关注的非 MPL 许可');
  lines.push('');
  lines.push('- **广义/备选许可表达式**：');
  lines.push(
    `  - \`MIT OR Apache-2.0 OR LGPL-2.1-or-later\`：${codeList(items('MIT OR Apache-2.0 OR LGPL-2.1-or-later'))}；`,
  );
  lines.push('    LGPL 仅作为 OR 备选出现，但最终选择与声明需法务确认；');
  lines.push(`  - \`CC0-1.0 OR MIT-0 OR Apache-2.0\`：${codeList(items('CC0-1.0 OR MIT-0 OR Apache-2.0'))}；`);
  const llvmItems = [
    ...items('Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT'),
    ...items('Apache-2.0 WITH LLVM-exception'),
  ];
  lines.push(`  - 含 \`Apache-2.0 WITH LLVM-exception\` 路径：${codeList(llvmItems)}；`);
  lines.push('- **需要保留版权/许可文本的主要家族**：MIT、Apache-2.0、BSD-3-Clause、ISC、Zlib、');
  lines.push(
    `  Unicode-3.0、Unlicense；其中 MIT 单列 ${count('MIT')} 项、Apache-2.0 单列 ${count('Apache-2.0')} 项、`,
  );
  lines.push(
    `  BSD-3-Clause 单列 ${count('BSD-3-Clause')} 项、ISC 单列 ${count('ISC')} 项、Zlib 单列 ${count('Zlib')} 项、Unicode-3.0 单列 ${count('Unicode-3.0')} 项；`,
  );
  lines.push(
    `- **MPL-2.0 已覆盖的 ${summary.mpl_listed_components} 项**：${codeList(items('MPL-2.0'))}；`,
  );
  const listedNonMpl = inventory.components.filter(
    (component) =>
      component.notice_status.startsWith('listed ') &&
      !component.license_expressions.includes('MPL-2.0'),
  ).length;
  lines.push(
    `  它们不应算作非 MPL 缺口；非 MPL 组件共 ${nonMplCount} 项，其中 ${listedNonMpl} 项已列于 THIRD_PARTY_NOTICES.md，${summary.components_without_full_third_party_notice_text} 项尚未列于该文件。`,
  );
  lines.push('');
  lines.push(`## 非 MPL 组件完整清单（${nonMplCount} 项）`);
  lines.push('');
  lines.push(
    `- 口径：根 SBOM 与桌面 SBOM 的 \`name@version\` 去重，排除 ${excluded.length} 个项目自有 crate 与 ${summary.mpl_listed_components} 个 MPL-2.0 组件；`,
  );
  lines.push('- 标记 `†` 的组件仅在根 SBOM 出现（不在桌面 SBOM）；');
  lines.push('- 许可证表达式原样取自 SBOM；`OR` 为备选路径，`AND` 表示同时适用；');
  lines.push('- 本清单覆盖全工作区/全平台解析图，不等于 Windows 发布物运行时组件集合。');
  lines.push('');
  for (const group of nonMpl) {
    lines.push(`### ${group.component_count} 项：\`${group.expression}\``);
    lines.push('');
    lines.push(
      group.components
        .map((item) => `\`${item}${rootOnly.has(item) ? ' †' : ''}\``)
        .join('、'),
    );
    lines.push('');
  }
  lines.push('## 完整清单');
  lines.push('');
  lines.push(
    `- 机器可读逐组件清单（${summary.unique_third_party_components} 项，含版本、表达式、根/桌面归属、purl、通知状态）：\`${INVENTORY_JSON}\`；`,
  );
  lines.push(`- 本清单不是发布物；\`${NOTICES}\` 未由本清单自动改写。`);

  return `${lines.join('\n')}\n`;
}

function main() {
  const args = process.argv.slice(2);
  const unknown = args.filter((arg) => arg !== '--write' && arg !== '--check');
  if (unknown.length > 0) {
    console.error(`component-inventory: unknown arguments: ${unknown.join(' ')}`);
    process.exitCode = 1;
    return;
  }
  const write = args.includes('--write');
  const inventory = buildInventory();
  const json = `${JSON.stringify(inventory, null, 2)}\n`;
  const markdown = buildMarkdown(inventory);
  const jsonPath = path.join(ROOT, INVENTORY_JSON);
  const markdownPath = path.join(ROOT, INVENTORY_MD);
  if (write) {
    fs.writeFileSync(jsonPath, json);
    fs.writeFileSync(markdownPath, markdown);
    console.log(
      `component-inventory: wrote ${inventory.components.length} components to ${INVENTORY_JSON} and ${INVENTORY_MD}`,
    );
    return;
  }
  const issues = [];
  for (const [relative, expected, actual] of [
    [INVENTORY_JSON, json, fs.existsSync(jsonPath) ? fs.readFileSync(jsonPath, 'utf8') : null],
    [INVENTORY_MD, markdown, fs.existsSync(markdownPath) ? fs.readFileSync(markdownPath, 'utf8') : null],
  ]) {
    if (actual !== expected) {
      issues.push(`${relative}: stale or missing; run node scripts/security/component-inventory.mjs --write`);
    }
  }
  if (issues.length > 0) {
    console.error('FAIL: component inventory');
    for (const issue of issues) console.error(`- ${issue}`);
    process.exitCode = 1;
    return;
  }
  console.log(
    `component-inventory: ${inventory.components.length} third-party components, ` +
      `${inventory.summary.components_without_full_third_party_notice_text} missing notices, ` +
      `${inventory.summary.mpl_listed_components} listed MPL-2.0`,
  );
}

main();
