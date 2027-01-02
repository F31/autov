import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import readline from 'node:readline';

const root = process.cwd();
const workspace = path.resolve('target/desktop-cdp-v093-ws');
const mcpExe = path.resolve('target/x86_64-pc-windows-msvc/release/autov-mcp.exe');
const cliExe = path.resolve('target/x86_64-pc-windows-msvc/release/autov.exe');
const outDir = path.join(root, 'target', 'v093-t01-semantic');
fs.mkdirSync(outDir, { recursive: true });

const projectId = 'project-1798846800892';
const rev5 = 'rev-fab782828b74-5';
const rev4 = 'rev-fab782828b74-4';
const sceneId = 'scene-1798846801818-1';
const layerA = 'layer-1798846804905-3';
const layerB = 'layer-1798849840726-3';
const oldV5Plan = 'plan-dd275afc0c8c5a2a0c22e3af';

const child = spawn(mcpExe, ['--workspace', workspace], {
  stdio: ['pipe', 'pipe', 'pipe'],
  env: { ...process.env, AUTOV_WORKSPACE: workspace, AUTOV_NO_AUTOSTART: '1' },
});
let stderr = '';
child.stderr.on('data', (data) => { stderr += String(data); });
const rl = readline.createInterface({ input: child.stdout });
let nextId = 0;
const pending = new Map();
rl.on('line', (line) => {
  let message;
  try { message = JSON.parse(line); } catch { return; }
  if (message.id && pending.has(message.id)) {
    const { resolve, timer } = pending.get(message.id);
    clearTimeout(timer);
    pending.delete(message.id);
    resolve(message);
  }
});
child.on('exit', (code) => {
  for (const { reject, timer } of pending.values()) {
    clearTimeout(timer);
    reject(new Error(`MCP exited before response: ${code}`));
  }
  pending.clear();
});
const rpc = (method, params) => new Promise((resolve, reject) => {
  const id = ++nextId;
  const timer = setTimeout(() => {
    pending.delete(id);
    reject(new Error(`MCP ${method} timed out`));
  }, 60000);
  pending.set(id, { resolve, reject, timer });
  child.stdin.write(JSON.stringify({ jsonrpc: '2.0', id, method, params }) + '\n');
});

function runCli(args) {
  const result = spawnSync(cliExe, args, {
    encoding: 'utf8',
    cwd: root,
    timeout: 60000,
    maxBuffer: 32 * 1024 * 1024,
    env: { ...process.env, AUTOV_WORKSPACE: workspace, AUTOV_NO_AUTOSTART: '1' },
  });
  return {
    args,
    status: result.status,
    stdout: result.stdout || '',
    stderr: result.stderr || '',
    error: result.error ? String(result.error) : null,
  };
}
function parseText(result) {
  if (result?.isError) return null;
  try { return JSON.parse(result.content?.[0]?.text ?? ''); } catch { return null; }
}
function firstText(result) {
  return String(result?.content?.[0]?.text ?? '');
}
function assert(condition, message) {
  if (!condition) throw new Error(`ASSERTION FAILED: ${message}`);
}
async function mcpHead(label) {
  const response = await rpc('tools/call', {
    name: 'list_projects',
    arguments: { workspace_id: 'default', actor_id: 'local-user' },
  });
  const result = response.result;
  assert(!result?.isError, `${label}: list_projects failed: ${firstText(result)}`);
  const parsed = parseText(result);
  assert(parsed?.response === 'project_cards' && Array.isArray(parsed.content), `${label}: unexpected list_projects response`);
  const card = parsed.content.find((entry) => entry.project?.project_id === projectId);
  assert(card, `${label}: project card missing`);
  return {
    label,
    head: card.project.head_revision_id,
    head_number: card.project.head_revision_number,
    aggregate_version: card.project.aggregate_version,
    state: card.project.state,
    writable: card.writable,
  };
}
function findKeys(value, matcher, found = []) {
  if (Array.isArray(value)) {
    for (const item of value) findKeys(item, matcher, found);
  } else if (value && typeof value === 'object') {
    for (const [key, item] of Object.entries(value)) {
      if (matcher(key)) found.push(key);
      findKeys(item, matcher, found);
    }
  }
  return found;
}

const outputs = { schema_version: 1, date: '2027-01-02', case: 'V093-T01 real MCP/CLI semantic target evidence', workspace, projectId, rev5, rev4, sceneId, layerA, layerB, oldV5Plan, cases: {} };
const errors = [];

const requestBodies = {
  unique_single: {
    query: { revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'slot', name: 'title' }, contract_version: { kind: 'revision' }, selection: { kind: 'single' } },
    declarations: [{ revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'slot', name: 'title' }, target: { kind: 'layer', layer_id: layerA }, contract_version: { kind: 'revision' }, source: 'test:v093-t01#slot:title', locked: false }],
  },
  empty_declarations: {
    query: { revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'slot', name: 'missing' }, contract_version: { kind: 'revision' }, selection: { kind: 'single' } },
    declarations: [],
  },
  ambiguous_single: {
    query: { revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'group', name: 'pair' }, contract_version: { kind: 'revision' }, selection: { kind: 'single' } },
    declarations: [
      { revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'group', name: 'pair' }, target: { kind: 'layer', layer_id: layerA }, contract_version: { kind: 'revision' }, source: 'test:v093-t01#group:pair:a', locked: false },
      { revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'group', name: 'pair' }, target: { kind: 'layer', layer_id: layerB }, contract_version: { kind: 'revision' }, source: 'test:v093-t01#group:pair:b', locked: false },
    ],
  },
  locked_target: {
    query: { revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'slot', name: 'locked' }, contract_version: { kind: 'revision' }, selection: { kind: 'single' } },
    declarations: [{ revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'slot', name: 'locked' }, target: { kind: 'layer', layer_id: layerA }, contract_version: { kind: 'revision' }, source: 'test:v093-t01#slot:locked', locked: true }],
  },
  stale_declaration_revision: {
    query: { revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'slot', name: 'title' }, contract_version: { kind: 'revision' }, selection: { kind: 'single' } },
    declarations: [{ revision_id: rev4, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'slot', name: 'title' }, target: { kind: 'layer', layer_id: layerA }, contract_version: { kind: 'revision' }, source: 'test:v093-t01#slot:title:rev4', locked: false }],
  },
  stale_query_revision: {
    query: { revision_id: rev4, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'slot', name: 'title' }, contract_version: { kind: 'revision' }, selection: { kind: 'single' } },
    declarations: [{ revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'slot', name: 'title' }, target: { kind: 'layer', layer_id: layerA }, contract_version: { kind: 'revision' }, source: 'test:v093-t01#slot:title:rev5', locked: false }],
  },
  scope_version_mismatch: {
    query: { revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'slot', name: 'title' }, contract_version: { kind: 'component_pack', pack_id: 'pack-unknown', version: '1.0.0', hash: 'a'.repeat(64) }, selection: { kind: 'single' } },
    declarations: [],
  },
  target_outside_scope: {
    query: { revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'slot', name: 'title' }, contract_version: { kind: 'revision' }, selection: { kind: 'single' } },
    declarations: [{ revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'slot', name: 'title' }, target: { kind: 'scene', scene_id: 'scene-other' }, contract_version: { kind: 'revision' }, source: 'test:v093-t01#slot:title:outside', locked: false }],
  },
  target_not_in_composition: {
    query: { revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'slot', name: 'title' }, contract_version: { kind: 'revision' }, selection: { kind: 'single' } },
    declarations: [{ revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'slot', name: 'title' }, target: { kind: 'layer', layer_id: 'layer-not-in-composition' }, contract_version: { kind: 'revision' }, source: 'test:v093-t01#slot:title:missing', locked: false }],
  },
  explicit_multiple: {
    query: { revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'role', name: 'card-parts' }, contract_version: { kind: 'revision' }, selection: { kind: 'multiple', max_matches: 2 } },
    declarations: [
      { revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'role', name: 'card-parts' }, target: { kind: 'layer', layer_id: layerA }, contract_version: { kind: 'revision' }, source: 'test:v093-t01#role:card-parts:a', locked: false },
      { revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'role', name: 'card-parts' }, target: { kind: 'layer', layer_id: layerB }, contract_version: { kind: 'revision' }, source: 'test:v093-t01#role:card-parts:b', locked: false },
    ],
  },
  selection_limit: {
    query: { revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'role', name: 'card-parts' }, contract_version: { kind: 'revision' }, selection: { kind: 'multiple', max_matches: 1 } },
    declarations: [
      { revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'role', name: 'card-parts' }, target: { kind: 'layer', layer_id: layerA }, contract_version: { kind: 'revision' }, source: 'test:v093-t01#role:card-parts:a', locked: false },
      { revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'role', name: 'card-parts' }, target: { kind: 'layer', layer_id: layerB }, contract_version: { kind: 'revision' }, source: 'test:v093-t01#role:card-parts:b', locked: false },
    ],
  },
  invalid_selection_limit: {
    query: { revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'slot', name: 'title' }, contract_version: { kind: 'revision' }, selection: { kind: 'multiple', max_matches: 0 } },
    declarations: [],
  },
  cue_target_unavailable: {
    query: { revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'role', name: 'captions' }, contract_version: { kind: 'revision' }, selection: { kind: 'single' } },
    declarations: [{ revision_id: rev5, scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'role', name: 'captions' }, target: { kind: 'cue', cue_id: 'cue-1' }, contract_version: { kind: 'revision' }, source: 'test:v093-t01#role:captions', locked: false }],
  },
  model_target_unavailable: {
    query: { revision_id: rev5, scope: { kind: 'model', asset_id: 'asset-1' }, key: { kind: 'slot', name: 'title' }, contract_version: { kind: 'model_asset', asset_id: 'asset-1', version: '1.0.0', hash: 'a'.repeat(64) }, selection: { kind: 'single' } },
    declarations: [{ revision_id: rev5, scope: { kind: 'model', asset_id: 'asset-1' }, key: { kind: 'slot', name: 'title' }, target: { kind: 'model_part', asset_id: 'asset-1', part_id: 'mesh' }, contract_version: { kind: 'model_asset', asset_id: 'asset-1', version: '1.0.0', hash: 'a'.repeat(64) }, source: 'test:v093-t01#slot:title:model', locked: false }],
  },
  missing_revision: {
    query: { revision_id: 'rev-missing', scope: { kind: 'scene', scene_id: sceneId }, key: { kind: 'slot', name: 'title' }, contract_version: { kind: 'revision' }, selection: { kind: 'single' } },
    declarations: [],
  },
};

const expectations = {
  unique_single: { error: null, target: layerA },
  empty_declarations: { error: 'not_found', includes: 'semantic target does not resolve' },
  ambiguous_single: { error: 'validation_failed', includes: 'semantic target is ambiguous' },
  locked_target: { error: 'validation_failed', includes: 'semantic target is locked' },
  stale_declaration_revision: { error: 'not_found', includes: 'semantic target does not resolve' },
  stale_query_revision: { error: 'not_found', includes: 'semantic target does not resolve' },
  scope_version_mismatch: { error: 'validation_failed', includes: 'semantic query scope and contract version do not match' },
  target_outside_scope: { error: 'validation_failed', includes: 'semantic target scene does not match the query scope' },
  target_not_in_composition: { error: 'not_found', includes: 'layer target is not in the scoped scene' },
  explicit_multiple: { error: null, targets: [layerA, layerB] },
  selection_limit: { error: 'validation_failed', includes: 'semantic target selection exceeds the contract limit' },
  invalid_selection_limit: { error: 'validation_failed', includes: 'multiple semantic selection must allow at least one match' },
  cue_target_unavailable: { error: 'unsupported_capability', includes: 'cue semantic targets require the Cue model' },
  model_target_unavailable: { error: 'unsupported_capability', includes: 'model semantic targets require a model entity in the Base IR' },
  missing_revision: { error: 'not_found', includes: 'was not found' },
};

try {
  await rpc('initialize', { protocolVersion: '2025-06-18' });
  child.stdin.write(JSON.stringify({ jsonrpc: '2.0', method: 'notifications/initialized' }) + '\n');
  outputs.headBefore = await mcpHead('before semantic tests');
  assert(outputs.headBefore.head === rev5, `expected head ${rev5}, got ${outputs.headBefore.head}`);

  const oldPlanBeforeRes = await rpc('tools/call', { name: 'get_plan', arguments: { plan_id: oldV5Plan } });
  const oldPlanBefore = oldPlanBeforeRes.result;
  outputs.oldPlanBefore = oldPlanBefore;
  const oldPlanBeforeParsed = parseText(oldPlanBefore);
  assert(oldPlanBeforeParsed, 'old v5 plan must be readable');
  outputs.oldPlanPin = {
    plan_id: oldPlanBeforeParsed.content.plan_id,
    canonical_plan_hash: oldPlanBeforeParsed.content.canonical_plan_hash,
    revision_id: oldPlanBeforeParsed.content.contract.body.revision_id,
    forbidden_semantic_keys: findKeys(oldPlanBeforeParsed, (key) => /semantic|declaration|slot_name/i.test(key)),
  };
  assert(outputs.oldPlanPin.revision_id === rev5, 'old plan must remain pinned to v5');

  for (const [name, body] of Object.entries(requestBodies)) {
    const file = path.join(outDir, `request-${name}.json`);
    fs.writeFileSync(file, JSON.stringify(body, null, 2));
    const response = await rpc('tools/call', { name: 'resolve_semantic_target', arguments: body });
    const result = response.result;
    outputs.cases[name] = { request: body, mcp: result ?? response };
    if (!result) throw new Error(`${name}: MCP RPC error ${JSON.stringify(response.error)}`);
    const expected = expectations[name];
    if (expected.error) {
      assert(result.isError === true, `${name} must be rejected`);
      const code = result.structuredContent?.error?.code;
      const text = firstText(result);
      assert(code === expected.error, `${name} code ${code} != ${expected.error}`);
      assert(text.includes(expected.includes), `${name} message ${text} lacks ${expected.includes}`);
      console.log('CASE', name, 'REJECTED', code, text);
    } else if (expected.target) {
      assert(!result.isError, `${name} must resolve: ${firstText(result)}`);
      const parsed = parseText(result);
      outputs.cases[name].parsed = parsed;
      assert(parsed.response === 'semantic_target', `${name} response`);
      assert(parsed.content.kind === 'unique', `${name} unique kind`);
      assert(parsed.content.target.kind === 'layer' && parsed.content.target.layer_id === expected.target, `${name} stable layer target`);
      console.log('CASE', name, 'UNIQUE', JSON.stringify(parsed.content));
    } else if (expected.targets) {
      assert(!result.isError, `${name} must resolve: ${firstText(result)}`);
      const parsed = parseText(result);
      outputs.cases[name].parsed = parsed;
      assert(parsed.response === 'semantic_target', `${name} response`);
      assert(parsed.content.kind === 'multiple', `${name} multiple kind`);
      const actual = parsed.content.matches.map((item) => item.target.layer_id);
      assert(JSON.stringify(actual) === JSON.stringify(expected.targets), `${name} sorted targets ${JSON.stringify(actual)}`);
      console.log('CASE', name, 'MULTIPLE', JSON.stringify(actual));
    }
  }

  const componentQuery = {
    revision_id: rev5,
    scope: { kind: 'component', instance_id: 'component-missing' },
    key: { kind: 'slot', name: 'title' },
    contract_version: { kind: 'component_pack', pack_id: 'pack-missing', version: '1.0.0', hash: 'a'.repeat(64) },
    selection: { kind: 'single' },
  };
  const componentRes = await rpc('tools/call', { name: 'resolve_component_semantic_target', arguments: { query: componentQuery } });
  outputs.componentMissing = componentRes.result;
  assert(componentRes.result?.isError === true, 'missing component instance must be rejected');
  assert(componentRes.result?.structuredContent?.error?.code === 'not_found', 'missing component code');
  assert(firstText(componentRes.result).includes('component instance is not in the fixed Composition'), 'missing component message');
  const componentCliFile = path.join(outDir, 'request-component-missing.json');
  fs.writeFileSync(componentCliFile, JSON.stringify({ query: componentQuery }, null, 2));
  console.log('COMPONENT_MISSING', firstText(componentRes.result));

  const compareRes = await rpc('tools/call', { name: 'compare_component_semantic_versions', arguments: { pack_id: 'pack-missing', from_version: '1.0.0', to_version: '1.1.0' } });
  outputs.compareMissing = compareRes.result;
  assert(compareRes.result?.isError === true, 'missing pack comparison must be rejected');
  assert(compareRes.result?.structuredContent?.error?.code === 'not_found', 'compare missing code');
  assert(firstText(compareRes.result).includes('is not registered'), 'compare missing message');
  console.log('COMPARE_MISSING', firstText(compareRes.result));

  const multipleParsed = outputs.cases.explicit_multiple.parsed;
  assert(multipleParsed, 'explicit multiple resolution missing');
  const resolvedIds = multipleParsed.content.matches.map((item) => item.target.layer_id);
  const commands = resolvedIds.map((layerId, index) => ({
    command: 'set_layer_opacity',
    scene_id: sceneId,
    layer_id: layerId,
    opacity: index === 0 ? 0.85 : 0.75,
  }));
  const previewArgs = {
    workspace_id: 'default',
    project_id: projectId,
    actor_id: 'local-user',
    base_revision_id: rev5,
    targets: [{ kind: 'scene', scene_id: sceneId }],
    input_drafts: [],
    commands,
  };
  const previewRes = await rpc('tools/call', { name: 'preview_change', arguments: previewArgs });
  const previewResult = previewRes.result;
  outputs.preview = { arguments: previewArgs, mcp: previewResult };
  assert(!previewResult?.isError, `preview failed: ${firstText(previewResult)}`);
  const previewParsed = parseText(previewResult);
  outputs.preview.parsed = previewParsed;
  console.log('PREVIEW', JSON.stringify({ proposal_id: previewParsed.content.proposal_id, changed_objects: previewParsed.content.changed_objects, warnings: previewParsed.content.warnings }));
  assert(previewParsed.content.changed_objects.length === 2, 'preview must change exactly two explicit layer IDs');
  assert(previewParsed.content.base_revision_id === rev5, 'preview base revision');
  outputs.headAfterPreview = await mcpHead('after preview before adoption');
  assert(outputs.headAfterPreview.head === rev5, 'preview must not advance head');

  const proposalId = previewParsed.content.proposal_id;
  const adoptArgs = {
    workspace_id: 'default',
    project_id: projectId,
    actor_id: 'local-user',
    proposal_id: proposalId,
    expected_base_revision_id: rev5,
    expected_input_drafts: [],
    idempotency_key: 'v093-t01-semantic-multiple-adopt',
  };
  const adoptRes = await rpc('tools/call', { name: 'adopt_proposal', arguments: adoptArgs });
  const adoptResult = adoptRes.result;
  outputs.adopt = { arguments: adoptArgs, mcp: adoptResult };
  assert(!adoptResult?.isError, `adopt failed: ${firstText(adoptResult)}`);
  const adoptParsed = parseText(adoptResult);
  outputs.adopt.parsed = adoptParsed;
  console.log('ADOPT', JSON.stringify({ revision_id: adoptParsed.content.revision?.revision_id, changed_objects: adoptParsed.content.changed_objects, unchanged: adoptParsed.content.unchanged }));
  const newRevisionId = adoptParsed.content.revision?.revision_id;
  assert(typeof newRevisionId === 'string' && newRevisionId !== rev5, 'adoption must create a new revision');
  const newLayers = adoptParsed.content.revision.composition.scenes[0].layers;
  const opacities = Object.fromEntries(newLayers.map((layer) => [layer.id, layer.opacity]));
  outputs.adopt.layer_opacities = opacities;
  assert(
    Math.abs(opacities[layerA] - 0.85) < 1e-6 && Math.abs(opacities[layerB] - 0.75) < 1e-6,
    `unexpected opacities ${JSON.stringify(opacities)}`,
  );

  outputs.headAfterAdopt = await mcpHead('after adoption');
  assert(outputs.headAfterAdopt.head === newRevisionId, 'head must equal newly adopted revision');
  assert(outputs.headAfterAdopt.head === 'rev-fab782828b74-6', 'expected adoption to create revision 6');

  const oldPlanAfterRes = await rpc('tools/call', { name: 'get_plan', arguments: { plan_id: oldV5Plan } });
  outputs.oldPlanAfter = oldPlanAfterRes.result;
  const oldPlanAfterParsed = parseText(oldPlanAfterRes.result);
  assert(oldPlanAfterParsed, 'old v5 plan must remain readable after adoption');
  outputs.oldPlanPinAfter = {
    plan_id: oldPlanAfterParsed.content.plan_id,
    canonical_plan_hash: oldPlanAfterParsed.content.canonical_plan_hash,
    revision_id: oldPlanAfterParsed.content.contract.body.revision_id,
  };
  assert(outputs.oldPlanPinAfter.canonical_plan_hash === outputs.oldPlanPin.canonical_plan_hash, 'old plan hash must not change');
  assert(outputs.oldPlanPinAfter.revision_id === rev5, 'old plan must not be redirected to the new revision');
  console.log('OLD_PLAN_PINNED', JSON.stringify(outputs.oldPlanPinAfter));

  const oldRev5Res = await rpc('tools/call', { name: 'get_revision', arguments: { revision_id: rev5 } });
  outputs.rev5After = oldRev5Res.result;
  const oldRev5Parsed = parseText(oldRev5Res.result);
  const oldOpacities = Object.fromEntries(oldRev5Parsed.content.composition.scenes[0].layers.map((layer) => [layer.id, layer.opacity]));
  outputs.rev5After.opacities = oldOpacities;
  assert(oldOpacities[layerA] === 1 && oldOpacities[layerB] === 1, 'old revision content must remain unchanged');
  console.log('OLD_REV5_UNCHANGED', JSON.stringify(oldOpacities));

  const oldRevisionQuery = await rpc('tools/call', { name: 'resolve_semantic_target', arguments: requestBodies.unique_single });
  outputs.oldRevisionQueryAfterAdopt = oldRevisionQuery.result;
  assert(!oldRevisionQuery.result?.isError, 'old revision semantic query must still resolve within its pinned revision');
  const oldRevisionResolved = parseText(oldRevisionQuery.result);
  assert(oldRevisionResolved.content.target.layer_id === layerA, 'old revision query must resolve to the same layer');

  child.stdin.end();
  child.kill();
  await new Promise((resolve) => setTimeout(resolve, 600));
  outputs.mcpClosedBeforeCli = true;

  for (const [name, body] of Object.entries(requestBodies)) {
    const file = path.join(outDir, `request-${name}.json`);
    const cli = runCli(['semantic-resolve', '--file', path.relative(root, file)]);
    outputs.cases[name].cli = cli;
    const expected = expectations[name];
    if (cli.status === 0) {
      const cliParsed = JSON.parse(cli.stdout.replace(/^\uFEFF/, ''));
      outputs.cases[name].cliParsed = cliParsed;
      if (expected.error) throw new Error(`${name}: CLI unexpectedly succeeded`);
      console.log('CLI_CASE', name, cliParsed.response, cliParsed.content?.kind ?? '');
    } else {
      if (!expected.error) throw new Error(`${name}: CLI failed with ${cli.status}: ${cli.stdout} ${cli.stderr}`);
      let cliError = null;
      try { cliError = JSON.parse(cli.stdout.replace(/^\uFEFF/, '')); } catch {}
      outputs.cases[name].cliParsed = cliError;
      console.log('CLI_CASE', name, 'REJECTED status', cli.status, 'stdout', cli.stdout.slice(0, 180).replace(/\s+/g, ' '), 'stderr', cli.stderr.slice(0, 180).replace(/\s+/g, ' '));
    }
  }
  outputs.componentMissingCli = runCli(['semantic-resolve-component', '--file', path.relative(root, componentCliFile)]);
  outputs.componentMissingCliParsed = (() => {
    try { return JSON.parse(outputs.componentMissingCli.stdout.replace(/^\uFEFF/, '')); } catch { return null; }
  })();
  const cliProject = runCli(['project', 'get', projectId]);
  outputs.cliFinalProject = cliProject;
  assert(cliProject.status === 0, `final CLI project get failed: ${cliProject.stderr}`);
  const cliProjectParsed = JSON.parse(cliProject.stdout.replace(/^\uFEFF/, ''));
  assert(cliProjectParsed.content.head_revision_id === newRevisionId, 'CLI final head must equal adopted revision');
  outputs.cliFinalProject.head = cliProjectParsed.content.head_revision_id;
  outputs.cliFinalProject.head_number = cliProjectParsed.content.head_revision_number;
  console.log('CLI_FINAL_HEAD', outputs.cliFinalProject.head);

  outputs.summary = {
    unique_layer: outputs.cases.unique_single.parsed.content.target,
    rejected_cases: Object.entries(outputs.cases).filter(([, value]) => value.mcp?.isError).map(([name, value]) => ({ name, code: value.mcp.structuredContent?.error?.code, message: firstText(value.mcp) })),
    multiple_targets: resolvedIds,
    preview_proposal_id: proposalId,
    preview_changed_objects: previewParsed.content.changed_objects,
    adoption_revision_id: newRevisionId,
    head_before: outputs.headBefore.head,
    head_after_preview: outputs.headAfterPreview.head,
    head_after_adopt: outputs.headAfterAdopt.head,
    old_plan_revision_after_adopt: outputs.oldPlanPinAfter.revision_id,
    old_plan_hash_unchanged: outputs.oldPlanPinAfter.canonical_plan_hash === outputs.oldPlanPin.canonical_plan_hash,
  };
} catch (error) {
  errors.push(String(error?.stack ?? error));
  console.log('TEST_ERROR', String(error?.message ?? error));
} finally {
  outputs.errors = errors;
  outputs.stderr = stderr;
  fs.writeFileSync(path.join(root, 'target', 'v093-07-semantic-results.json'), JSON.stringify(outputs, null, 2));
  try { child.stdin.end(); } catch {}
  try { child.kill(); } catch {}
  await new Promise((resolve) => setTimeout(resolve, 400));
  console.log(errors.length ? 'V093_T01_SEMANTIC_FAILED' : 'V093_T01_SEMANTIC_DONE');
  process.exit(errors.length ? 1 : 0);
}
