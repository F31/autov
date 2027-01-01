#!/usr/bin/env node
// Derive the Windows-normal distribution-candidate component view from the
// dependency budget tree and the canonical component inventory.
//
//   node scripts/security/windows-distribution-candidates.mjs --check
//   node scripts/security/windows-distribution-candidates.mjs --write
//
// This is an engineering candidate set for review, not a legal determination of
// the notice scope. It does not edit deployment/THIRD_PARTY_NOTICES.md.

import fs from 'node:fs';
import path from 'node:path';
import {
  ROOT,
  compareText,
  summarize,
  treeLines,
  workspacePackageNames,
} from './dependency-tree.mjs';

const BUDGET = 'docs/security/dependency-budget.json';
const INVENTORY =
  'reports/S1-2027-01-01-v096-security-12.4-third-party-license-inventory.json';
const REPORT_JSON = 'reports/S1-2027-01-01-v096-windows-normal-distribution-candidates.json';
const REPORT_MD = 'reports/S1-2027-01-01-v096-windows-normal-distribution-candidates.md';
const NOTICES = 'deployment/THIRD_PARTY_NOTICES.md';

function readJson(relative) {
  return JSON.parse(fs.readFileSync(path.join(ROOT, relative), 'utf8'));
}

function nameOf(spec) {
  return spec.slice(0, spec.lastIndexOf('@'));
}

function identity(component) {
  return `${component.name}@${component.version}`;
}

function codeList(items) {
  return items.length > 0 ? items.map((item) => `\`${item}\``).join('、') : '无';
}

function buildReport() {
  const policy = readJson(BUDGET);
  const inventory = readJson(INVENTORY);
  if (inventory.schema_version !== 1) throw new Error('unsupported component inventory schema');
  if (!policy.scopes?.root || !policy.scopes?.desktop) {
    throw new Error('dependency budget must define root and desktop scopes');
  }
  if (!Array.isArray(inventory.components)) throw new Error('inventory components are required');

  const projectNames = new Set();
  for (const scope of Object.values(policy.scopes)) {
    for (const name of workspacePackageNames(scope.manifest_path)) projectNames.add(name);
  }

  const scopeSets = new Map();
  for (const [scopeName, scope] of Object.entries(policy.scopes)) {
    const summary = summarize(treeLines(policy.target, scope.manifest_path), projectNames);
    const active = new Set(
      summary.specs.filter((spec) => !projectNames.has(nameOf(spec))),
    );
    scopeSets.set(scopeName, active);
  }

  const union = new Set();
  for (const active of scopeSets.values()) {
    for (const spec of active) union.add(spec);
  }
  const rootSet = scopeSets.get('root');
  const desktopSet = scopeSets.get('desktop');
  const inventoryById = new Map(inventory.components.map((component) => [identity(component), component]));
  const missing = [...union].filter((spec) => !inventoryById.has(spec)).sort(compareText);
  if (missing.length > 0) {
    throw new Error(
      `active Windows packages missing from component inventory: ${missing.join(', ')}; ` +
        'regenerate reports/S1-2027-01-01-v096-security-12.4-third-party-license-inventory.json',
    );
  }

  const components = inventory.components
    .filter((component) => union.has(identity(component)))
    .map((component) => ({
      name: component.name,
      version: component.version,
      purl: component.purl,
      license_expressions: component.license_expressions,
      expression_text: component.expression_text,
      in_windows_normal_root: rootSet.has(identity(component)),
      in_windows_normal_desktop: desktopSet.has(identity(component)),
      listed_in_notices: component.notice_status.startsWith('listed '),
      notice_status: component.notice_status,
    }));
  if (components.length !== union.size) {
    throw new Error(
      `candidate component count ${components.length} does not match union ${union.size}`,
    );
  }

  const summary = {
    root_windows_normal_third_party_packages: rootSet.size,
    desktop_windows_normal_third_party_packages: desktopSet.size,
    union_candidate_components: components.length,
    candidates_listed_in_notices: components.filter((component) => component.listed_in_notices).length,
    candidates_missing_full_notices: components.filter((component) => !component.listed_in_notices).length,
    inventory_third_party_components: inventory.components.length,
    inventory_not_in_windows_normal_candidates: inventory.components.length - components.length,
  };
  if (
    summary.candidates_listed_in_notices + summary.candidates_missing_full_notices !==
    summary.union_candidate_components
  ) {
    throw new Error('candidate notice partition is inconsistent');
  }

  const report = {
    schema_version: 1,
    generated_by: 'scripts/security/windows-distribution-candidates.mjs',
    date: policy.baseline_recorded_at ?? null,
    target: policy.target,
    edges: 'normal',
    sources: {
      inventory: INVENTORY,
      dependency_budget: BUDGET,
      notices: NOTICES,
    },
    scope:
      'union of third-party packages in the active Windows normal dependency trees of the root workspace and desktop shell',
    disclaimer:
      'Engineering candidate for review, not a legal determination of the distributed notice set. ' +
      'It includes normal dependencies of proc-macro/codegen crates and excludes dev/test dependencies, ' +
      'other target platforms, and disabled optional features; the final notice scope requires owner/legal confirmation.',
    summary,
    components,
  };
  return { report, markdown: buildMarkdown(report, inventory) };
}

function buildMarkdown(report, inventory) {
  const summary = report.summary;
  const lines = [];
  lines.push('# Windows 分发第三方组件候选集（工程准备）');
  lines.push('');
  lines.push(
    `> 由 \`scripts/security/windows-distribution-candidates.mjs\` 生成，目标 \`${report.target}\`。` +
      '这是工程候选集，不是所有者/法务确定的分发声明范围，也不修改 `deployment/THIRD_PARTY_NOTICES.md`。',
  );
  lines.push('');
  lines.push('## 口径');
  lines.push('');
  lines.push(
    `- 数据源：Windows normal 依赖树（根工作区与桌面壳）与 \`${INVENTORY}\`；`,
  );
  lines.push(
    `- 只包含第三方组件（排除 ${inventory.workspace_owned_crates_excluded.length} 个项目自有 crate：` +
      `${codeList(inventory.workspace_owned_crates_excluded)}），按 \`purl\`/\`name@version\` 去重；`,
  );
  lines.push(
    '- 保守上界：包含 proc-macro/codegen 链上的 normal 依赖；排除 dev/test、其他平台目标、未启用可选特性与锁文件中未激活的组件；',
  );
  lines.push(
    '- “不在候选集”不代表不需要声明；最终随包声明范围必须由所有者/法务确认。',
  );
  lines.push('');
  lines.push('## 汇总');
  lines.push('');
  lines.push('| 项 | 数量 |');
  lines.push('|---|---:|');
  lines.push(
    `| Windows normal 根工作区活跃第三方包 | ${summary.root_windows_normal_third_party_packages} |`,
  );
  lines.push(
    `| Windows normal 桌面壳活跃第三方包 | ${summary.desktop_windows_normal_third_party_packages} |`,
  );
  lines.push(`| 合并候选组件 | ${summary.union_candidate_components} |`);
  lines.push(
    `| 候选组件已在 THIRD_PARTY_NOTICES.md 列出 | ${summary.candidates_listed_in_notices} |`,
  );
  lines.push(
    `| 候选组件缺完整第三方声明 | ${summary.candidates_missing_full_notices} |`,
  );
  lines.push(
    `| 完整 SBOM 第三方组件（参考） | ${summary.inventory_third_party_components} |`,
  );
  lines.push(
    `| SBOM 中不属于 Windows normal 候选的组件 | ${summary.inventory_not_in_windows_normal_candidates} |`,
  );
  lines.push('');
  const listed = report.components.filter((component) => component.listed_in_notices);
  lines.push(
    `已列声明的候选组件（${listed.length} 项）：` +
      `${codeList(listed.map((component) => identity(component)))}。`,
  );
  lines.push('');
  lines.push('## 候选组件（按许可证表达式分组）');
  lines.push('');
  const grouped = new Map();
  for (const component of report.components) {
    const key = component.expression_text;
    if (!grouped.has(key)) grouped.set(key, []);
    grouped.get(key).push(component);
  }
  const groups = [...grouped.entries()]
    .map(([expression, components]) => ({ expression, components }))
    .sort(
      (left, right) =>
        right.components.length - left.components.length ||
        compareText(left.expression, right.expression),
    );
  for (const group of groups) {
    lines.push(`### ${group.components.length} 项：\`${group.expression}\``);
    lines.push('');
    lines.push(
      group.components
        .map(
          (component) =>
            `\`${identity(component)}\`${component.listed_in_notices ? '（已列声明）' : ''}`,
        )
        .join('、'),
    );
    lines.push('');
  }
  lines.push('## 复现');
  lines.push('');
  lines.push('```powershell');
  lines.push('node scripts/security/component-inventory.mjs --check');
  lines.push('node scripts/security/windows-distribution-candidates.mjs --check');
  lines.push('```');
  lines.push('');
  lines.push(
    '候选集由依赖预算的 Windows normal 范围与组件清单交叉校验生成；完整逐组件数据见 JSON。',
  );
  return `${lines.join('\n')}\n`;
}

function main() {
  const args = process.argv.slice(2);
  const unknown = args.filter((arg) => arg !== '--write' && arg !== '--check');
  if (unknown.length > 0) {
    console.error(`windows-candidates: unknown arguments: ${unknown.join(' ')}`);
    process.exitCode = 1;
    return;
  }
  const write = args.includes('--write');
  const { report, markdown } = buildReport();
  const json = `${JSON.stringify(report, null, 2)}\n`;
  const jsonPath = path.join(ROOT, REPORT_JSON);
  const markdownPath = path.join(ROOT, REPORT_MD);
  if (write) {
    fs.writeFileSync(jsonPath, json);
    fs.writeFileSync(markdownPath, markdown);
    console.log(
      `windows-candidates: wrote ${report.components.length} candidates to ${REPORT_JSON} and ${REPORT_MD}`,
    );
    return;
  }
  const issues = [];
  for (const [relative, expected, actual] of [
    [REPORT_JSON, json, fs.existsSync(jsonPath) ? fs.readFileSync(jsonPath, 'utf8') : null],
    [REPORT_MD, markdown, fs.existsSync(markdownPath) ? fs.readFileSync(markdownPath, 'utf8') : null],
  ]) {
    if (actual !== expected) {
      issues.push(
        `${relative}: stale or missing; run node scripts/security/windows-distribution-candidates.mjs --write`,
      );
    }
  }
  if (issues.length > 0) {
    console.error('FAIL: windows distribution candidates');
    for (const issue of issues) console.error(`- ${issue}`);
    process.exitCode = 1;
    return;
  }
  console.log(
    `windows-candidates: root ${report.summary.root_windows_normal_third_party_packages}, ` +
      `desktop ${report.summary.desktop_windows_normal_third_party_packages}, ` +
      `union ${report.summary.union_candidate_components}, ` +
      `listed ${report.summary.candidates_listed_in_notices}, ` +
      `missing ${report.summary.candidates_missing_full_notices}`,
  );
}

main();
