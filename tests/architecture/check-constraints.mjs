#!/usr/bin/env node
// Architecture constraint checks for state ownership, private table access,
// version/migration continuity and reviewed manual checkpoints.
//
//   node tests/architecture/check-constraints.mjs
//   node tests/architecture/check-constraints.mjs --self-test

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const REGISTRY_PATH = path.join(ROOT, 'docs', 'architecture', 'constraint-checks.json');
const COMPONENT_REGISTRY_PATH = path.join(
  ROOT,
  'docs',
  'architecture',
  'component-registry.json',
);

function readRelative(relative) {
  return fs.readFileSync(path.join(ROOT, relative), 'utf8');
}

function lineNumber(source, index) {
  return source.slice(0, index).split('\n').length;
}

function parseSchema(source, tableSource = source) {
  const versionMatch = source.match(/pub\s+const\s+SCHEMA_VERSION:\s*u32\s*=\s*(\d+)\s*;/);
  const migrationsMatch = source.match(
    /const\s+MIGRATIONS\b[\s\S]*?=\s*&\[([\s\S]*?)\];/,
  );
  const declaredVersion = versionMatch ? Number(versionMatch[1]) : null;
  const migrations = migrationsMatch
    ? [...migrationsMatch[1].matchAll(/version:\s*(\d+|SCHEMA_VERSION)/g)].map((match) =>
        match[1] === 'SCHEMA_VERSION' ? declaredVersion : Number(match[1]),
      )
    : [];
  const tables = new Map();
  const tablePattern = /CREATE TABLE(?: IF NOT EXISTS)?\s+([A-Za-z0-9_]+)\s*\(([\s\S]*?)\n\);/g;
  let tableMatch;
  while ((tableMatch = tablePattern.exec(tableSource)) !== null) {
    const columns = new Set(
      [...tableMatch[2].matchAll(/^\s*([a-z_][a-z0-9_]*)\s+(?:TEXT|INTEGER|REAL|BLOB|NUMERIC)\b/gm)]
        .map((match) => match[1]),
    );
    tables.set(tableMatch[1], columns);
  }
  return {
    version: declaredVersion,
    migrations,
    tables,
  };
}

function parseRepositoryTables(source, schemaTables) {
  const starts = [
    ...source.matchAll(/^impl\s+(\w+)\s+for\s+SqliteRepositories/gm),
  ];
  const repositories = new Map();
  for (let index = 0; index < starts.length; index += 1) {
    const name = starts[index][1];
    if (name === 'Repositories') continue;
    const start = starts[index].index;
    const end = index + 1 < starts.length ? starts[index + 1].index : source.length;
    const block = source.slice(start, end);
    const tables = new Set();
    for (const table of schemaTables.keys()) {
      if (new RegExp(`\\b${table}\\b`).test(block)) tables.add(table);
    }
    repositories.set(name, tables);
  }
  return repositories;
}

function setEquals(left, right) {
  if (left.size !== right.size) return false;
  for (const value of left) if (!right.has(value)) return false;
  return true;
}

function ownershipIssues(registry, schema, repositories) {
  const issues = [];
  const ownership = registry.table_ownership;
  const internal = new Set(ownership?.internal_tables ?? []);
  const repositoryOwners = ownership?.repositories ?? {};
  const ownerByTable = new Map();
  for (const [repository, tables] of Object.entries(repositoryOwners)) {
    for (const table of tables) {
      if (ownerByTable.has(table)) {
        issues.push(`table ${table} is owned by both ${ownerByTable.get(table)} and ${repository}`);
      }
      ownerByTable.set(table, repository);
    }
  }
  for (const table of internal) {
    if (!schema.tables.has(table)) issues.push(`internal table ${table} is missing from the schema`);
  }
  for (const [table, repository] of ownerByTable) {
    if (!schema.tables.has(table)) {
      issues.push(`${repository} owns table ${table}, but the table is missing from the schema`);
    }
  }
  for (const table of schema.tables.keys()) {
    if (!internal.has(table) && !ownerByTable.has(table)) {
      issues.push(`schema table ${table} has no authoritative repository owner`);
    }
    if (internal.has(table) && ownerByTable.has(table)) {
      issues.push(`internal table ${table} must not also be owned by a repository`);
    }
  }
  for (const [repository, tables] of Object.entries(repositoryOwners)) {
    const actual = repositories.get(repository);
    if (!actual) {
      issues.push(`registered repository implementation ${repository} is missing`);
      continue;
    }
    const expected = new Set(tables);
    if (!setEquals(actual, expected)) {
      issues.push(
        `${repository} table access differs from the ownership registry: actual=[${[...actual].sort().join(', ')}]`,
      );
    }
  }
  for (const repository of repositories.keys()) {
    if (!Object.hasOwn(repositoryOwners, repository)) {
      issues.push(`repository implementation ${repository} is not registered`);
    }
  }
  for (const [table, repository] of Object.entries(registry.unique_writer_tables ?? {})) {
    if (ownerByTable.get(table) !== repository) {
      issues.push(`unique writer for ${table} must be ${repository}, got ${ownerByTable.get(table)}`);
    }
  }
  for (const [column, expectedTable] of Object.entries(
    registry.single_authority_columns ?? {},
  )) {
    const owners = [...schema.tables.entries()]
      .filter(([, columns]) => columns.has(column))
      .map(([table]) => table);
    if (owners.length !== 1 || owners[0] !== expectedTable) {
      issues.push(
        `single-authority column ${column} must occur only in ${expectedTable}, got [${owners.join(', ')}]`,
      );
    }
  }
  return issues;
}

function versionIssues(registry, schema, versionValues) {
  const issues = [];
  if (!Number.isInteger(schema.version) || schema.version <= 0) {
    issues.push('schema version constant is missing or not positive');
  } else if ((registry.schema?.migration_mode ?? 'chain') === 'baseline') {
    if (schema.migrations.length !== 1) {
      issues.push(
        `baseline schema must contain exactly one migration; found ${schema.migrations.length}`,
      );
    } else if (schema.migrations[0] !== schema.version) {
      issues.push(
        `baseline migration version ${schema.migrations[0]} must match schema version ${schema.version}`,
      );
    }
  } else {
    const expectedVersion = schema.version;
    if (schema.migrations.length !== expectedVersion) {
      issues.push(
        `schema declares version ${expectedVersion} but has ${schema.migrations.length} migrations`,
      );
    }
    for (let index = 0; index < schema.migrations.length; index += 1) {
      if (schema.migrations[index] !== index + 1) {
        issues.push(
          `schema migrations must be contiguous from 1; found ${schema.migrations[index]} at position ${index + 1}`,
        );
        break;
      }
    }
  }
  for (const entry of registry.version_constants ?? []) {
    const value = versionValues.get(entry.surface);
    if (!Number.isInteger(value) || value <= 0) {
      issues.push(`${entry.surface} version constant ${entry.constant} is missing or not positive`);
    }
  }
  const schemaSurface = (registry.version_constants ?? []).find(
    (entry) => entry.constant === registry.schema?.version_constant,
  );
  if (schemaSurface) {
    const declared = versionValues.get(schemaSurface.surface);
    if (declared !== schema.version) {
      issues.push(
        `${schemaSurface.surface} version ${declared} does not match schema version ${schema.version}`,
      );
    }
  }
  return issues;
}

function manualCheckpointIssues(registry) {
  const issues = [];
  const checkpoints = registry.manual_checkpoints;
  if (!Array.isArray(checkpoints) || checkpoints.length === 0) {
    return ['manual_checkpoints must be a non-empty array for non-automatable constraints'];
  }
  const ids = new Set();
  for (const checkpoint of checkpoints) {
    for (const field of ['id', 'requirement', 'owner', 'reviewed_at', 'automation', 'evidence']) {
      if (!checkpoint[field] || String(checkpoint[field]).trim() === '') {
        issues.push(`manual checkpoint is missing ${field}`);
      }
    }
    if (checkpoint.id) {
      if (ids.has(checkpoint.id)) issues.push(`duplicate manual checkpoint ${checkpoint.id}`);
      ids.add(checkpoint.id);
    }
    if (checkpoint.reviewed_at && !/^\d{4}-\d{2}-\d{2}$/.test(checkpoint.reviewed_at)) {
      issues.push(`manual checkpoint ${checkpoint.id} has an invalid reviewed_at`);
    }
  }
  return issues;
}

function registryShapeIssues(registry) {
  const issues = [];
  if (registry.schema_version !== 1) issues.push('constraint registry schema_version must be 1');
  if (!registry.table_ownership || typeof registry.table_ownership !== 'object') {
    issues.push('table_ownership must be an object');
  }
  if (!registry.schema || typeof registry.schema !== 'object') {
    issues.push('schema registry section must be an object');
  }
  if (!Array.isArray(registry.version_constants) || registry.version_constants.length === 0) {
    issues.push('version_constants must be a non-empty array');
  }
  if (!Array.isArray(registry.schema?.sql_allowed_files)) {
    issues.push('schema.sql_allowed_files must be an array');
  }
  if (registry.schema?.migration_mode && !['baseline', 'chain'].includes(registry.schema.migration_mode)) {
    issues.push('schema.migration_mode must be baseline or chain');
  }
  if (registry.schema?.migration_mode === 'baseline' && !registry.schema?.baseline_file) {
    issues.push('baseline schema mode requires schema.baseline_file');
  }
  return issues;
}

function walkProductionRustFiles(directory, output) {
  let entries;
  try {
    entries = fs.readdirSync(directory, { withFileTypes: true });
  } catch {
    return;
  }
  for (const entry of entries) {
    const full = path.join(directory, entry.name);
    if (entry.isDirectory()) {
      walkProductionRustFiles(full, output);
    } else if (entry.isFile() && entry.name.endsWith('.rs')) {
      const relative = path.relative(ROOT, full).replaceAll('\\', '/');
      if (relative.split('/').includes('src')) output.push(relative);
    }
  }
}

function productionFiles() {
  const componentRegistry = JSON.parse(fs.readFileSync(COMPONENT_REGISTRY_PATH, 'utf8'));
  const files = [];
  for (const pkg of componentRegistry.packages) {
    walkProductionRustFiles(path.join(ROOT, pkg.directory), files);
  }
  return [...new Set(files)].sort();
}

function tableReferenceIssues(inputs, schema) {
  const issues = [];
  for (const { file, source } of inputs) {
    for (const table of schema.tables.keys()) {
      const match = new RegExp(`\\b${table}\\b`).exec(source);
      if (match) {
        issues.push(
          `${file}:${lineNumber(source, match.index)}: production code outside infrastructure references private table ${table}`,
        );
      }
    }
  }
  return issues;
}

function outsideTableAccessIssues(schema, registry) {
  const allowed = new Set(registry.schema.sql_allowed_files ?? []);
  const inputs = productionFiles()
    .filter((file) => !allowed.has(file))
    .map((file) => ({ file, source: readRelative(file) }));
  return tableReferenceIssues(inputs, schema);
}

function readVersionValues(registry) {
  const values = new Map();
  for (const entry of registry.version_constants ?? []) {
    const source = readRelative(entry.file);
    const match = source.match(
      new RegExp(`pub\\s+const\\s+${entry.constant}:\\s*u32\\s*=\\s*(\\d+)\\s*;`),
    );
    if (match) values.set(entry.surface, Number(match[1]));
  }
  return values;
}

function auditRepository(registry) {
  const issues = registryShapeIssues(registry);
  const schemaSource = readRelative(registry.schema.file);
  const baselineFile = registry.schema.baseline_file;
  const tableSource =
    registry.schema.migration_mode === 'baseline' && baselineFile
      ? `${schemaSource}\n${readRelative(baselineFile)}`
      : schemaSource;
  const schema = parseSchema(schemaSource, tableSource);
  if (schema.tables.size === 0) issues.push('schema parser found no tables');
  const repositorySource = readRelative(registry.schema.repository_file);
  const repositories = parseRepositoryTables(repositorySource, schema.tables);
  const versionValues = readVersionValues(registry);
  issues.push(
    ...ownershipIssues(registry, schema, repositories),
    ...versionIssues(registry, schema, versionValues),
    ...manualCheckpointIssues(registry),
    ...outsideTableAccessIssues(schema, registry),
  );
  return {
    issues,
    tableCount: schema.tables.size,
    repositoryCount: repositories.size,
    versionCount: versionValues.size,
    checkpointCount: registry.manual_checkpoints?.length ?? 0,
  };
}

function selfTest() {
  const baseRegistry = {
    schema_version: 1,
    table_ownership: {
      internal_tables: ['schema_migrations'],
      repositories: {
        ProjectRepository: ['project_projects'],
        RevisionRepository: ['project_revisions'],
        JobRepository: ['job_jobs'],
      },
    },
    unique_writer_tables: {
      project_revisions: 'RevisionRepository',
      job_jobs: 'JobRepository',
    },
    single_authority_columns: { composition_json: 'project_revisions' },
    schema: {
      file: 'synthetic-schema.rs',
      version_constant: 'SCHEMA_VERSION',
      migrations_constant: 'MIGRATIONS',
      repository_file: 'synthetic-repositories.rs',
      sql_allowed_files: [
        'synthetic-schema.rs',
        'synthetic-repositories.rs',
      ],
    },
    version_constants: [
      { surface: 'sqlite_schema', file: 'synthetic-schema.rs', constant: 'SCHEMA_VERSION' },
    ],
    manual_checkpoints: [
      {
        id: 'reviewed-manual-check',
        requirement: 'review',
        owner: 'architecture',
        reviewed_at: '2026-12-17',
        automation: 'test',
        evidence: 'test',
      },
    ],
  };
  const baseSchema = {
    version: 1,
    migrations: [1],
    tables: new Map([
      ['schema_migrations', new Set(['version', 'applied_at_ms'])],
      ['project_projects', new Set(['project_id'])],
      ['project_revisions', new Set(['revision_id', 'composition_json'])],
      ['job_jobs', new Set(['job_id'])],
    ]),
  };
  const baseRepositories = new Map([
    ['ProjectRepository', new Set(['project_projects'])],
    ['RevisionRepository', new Set(['project_revisions'])],
    ['JobRepository', new Set(['job_jobs'])],
  ]);
  const goodIssues = [
    ...ownershipIssues(baseRegistry, baseSchema, baseRepositories),
    ...versionIssues(baseRegistry, baseSchema, new Map([['sqlite_schema', 1]])),
    ...manualCheckpointIssues(baseRegistry),
  ];
  if (goodIssues.length > 0) {
    throw new Error(`constraint self-test false positive: ${goodIssues.join('; ')}`);
  }
  const crossTable = new Map(baseRepositories);
  crossTable.set('ProjectRepository', new Set(['project_projects', 'job_jobs']));
  if (!ownershipIssues(baseRegistry, baseSchema, crossTable).some((issue) => issue.includes('ProjectRepository'))) {
    throw new Error('constraint self-test failed to detect cross-repository table access');
  }
  const duplicateRegistry = structuredClone(baseRegistry);
  duplicateRegistry.table_ownership.repositories.OtherRepository = ['project_revisions'];
  const duplicateRepositories = new Map(baseRepositories);
  duplicateRepositories.set('OtherRepository', new Set(['project_revisions']));
  if (
    !ownershipIssues(duplicateRegistry, baseSchema, duplicateRepositories).some((issue) =>
      issue.includes('owned by both'),
    )
  ) {
    throw new Error('constraint self-test failed to detect a duplicate table owner');
  }
  const extraSchema = structuredClone(baseSchema);
  extraSchema.tables.set('unowned_table', new Set(['id']));
  if (
    !ownershipIssues(baseRegistry, extraSchema, baseRepositories).some((issue) =>
      issue.includes('unowned_table'),
    )
  ) {
    throw new Error('constraint self-test failed to detect an unowned table');
  }
  const duplicateAuthority = structuredClone(baseSchema);
  duplicateAuthority.tables.get('job_jobs').add('composition_json');
  if (
    !ownershipIssues(baseRegistry, duplicateAuthority, baseRepositories).some((issue) =>
      issue.includes('single-authority column composition_json'),
    )
  ) {
    throw new Error('constraint self-test failed to detect a duplicated authority column');
  }
  const brokenVersion = structuredClone(baseSchema);
  brokenVersion.version = 3;
  brokenVersion.migrations = [1, 3];
  if (
    !versionIssues(baseRegistry, brokenVersion, new Map([['sqlite_schema', 3]])).some((issue) =>
      issue.includes('contiguous'),
    )
  ) {
    throw new Error('constraint self-test failed to detect a migration version gap');
  }
  const baselineRegistry = structuredClone(baseRegistry);
  baselineRegistry.schema.migration_mode = 'baseline';
  baselineRegistry.schema.baseline_file = 'synthetic-schema.sql';
  const baselineSchema = structuredClone(baseSchema);
  baselineSchema.version = 15;
  baselineSchema.migrations = [15];
  if (
    versionIssues(
      baselineRegistry,
      baselineSchema,
      new Map([['sqlite_schema', 15]]),
    ).length > 0
  ) {
    throw new Error('constraint self-test rejected a valid single baseline migration');
  }
  const baselineChain = structuredClone(baselineSchema);
  baselineChain.migrations = [14, 15];
  if (
    !versionIssues(
      baselineRegistry,
      baselineChain,
      new Map([['sqlite_schema', 15]]),
    ).some((issue) => issue.includes('exactly one migration'))
  ) {
    throw new Error('constraint self-test failed to detect a baseline migration chain');
  }
  const baselineMismatch = structuredClone(baselineSchema);
  baselineMismatch.migrations = [14];
  if (
    !versionIssues(
      baselineRegistry,
      baselineMismatch,
      new Map([['sqlite_schema', 15]]),
    ).some((issue) => issue.includes('baseline migration version'))
  ) {
    throw new Error('constraint self-test failed to detect a baseline version mismatch');
  }
  const missingOwner = structuredClone(baseRegistry);
  delete missingOwner.manual_checkpoints[0].owner;
  if (!manualCheckpointIssues(missingOwner).some((issue) => issue.includes('missing owner'))) {
    throw new Error('constraint self-test failed to detect a manual checkpoint without owner');
  }
  if (
    !tableReferenceIssues(
      [{ file: 'outside.rs', source: 'SELECT * FROM project_projects;' }],
      baseSchema,
    ).some((issue) => issue.includes('private table project_projects'))
  ) {
    throw new Error('constraint self-test failed to detect production SQL outside infrastructure');
  }
  console.log(
    'constraint self-test: detected 9 expected fixture violations and passed the owned baseline',
  );
}

function main() {
  const registry = JSON.parse(fs.readFileSync(REGISTRY_PATH, 'utf8'));
  if (process.argv.includes('--self-test')) {
    selfTest();
    return;
  }
  const result = auditRepository(registry);
  if (result.issues.length > 0) {
    console.error('FAIL: architecture constraint checks');
    for (const issue of result.issues) console.error(`- ${issue}`);
    process.exitCode = 1;
    return;
  }
  console.log(
    `constraint-check: ${result.tableCount} schema tables, ${result.repositoryCount} repositories, ${result.versionCount} version surfaces, ${result.checkpointCount} manual checkpoints verified`,
  );
}

main();
