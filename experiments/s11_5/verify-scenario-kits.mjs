// 11.5 Base ScenarioKit content + real sample verification.
// Content lives under packs/base-v092. This script registers real packs, renders
// real samples, imports legal example assets and registers the ready kits.

import { spawn, spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const packRoot = path.join(repoRoot, "packs/base-v092");
const samplesDir = path.join(packRoot, "samples");
const kitDir = path.join(packRoot, "scenario-kits");
const artifactDir = path.join(repoRoot, "target/s11_5-artifacts");

function parseArgs(argv) {
  const values = {};
  for (let index = 0; index < argv.length; index += 1) {
    const key = argv[index];
    if (!key.startsWith("--")) throw new Error(`unexpected argument: ${key}`);
    const value = argv[index + 1];
    if (value === undefined || value.startsWith("--")) throw new Error(`missing value for ${key}`);
    values[key.slice(2)] = value;
    index += 1;
  }
  return values;
}

const args = parseArgs(process.argv.slice(2));
const stamp = new Date().toISOString().replace(/[-:.TZ]/g, "").slice(0, 14);
const runId = (args["run-id"] ?? stamp).replace(/[^A-Za-z0-9-]/g, "");
const workspace = path.resolve(args.workspace ?? path.join(repoRoot, "target", `s11_5-kits-${runId}`));
const outFile = path.resolve(
  args.out ?? path.join(repoRoot, "reports/S1-2027-01-01-v096-scenario-kits-11.5-evidence.json"),
);
const autov = path.resolve(args.autov ?? path.join(repoRoot, "target/release/autov.exe"));
const approveExe = path.resolve(args.approve ?? path.join(repoRoot, "target/release/autov-approve.exe"));
const mcp = path.resolve(args.mcp ?? path.join(repoRoot, "target/release/autov-mcp.exe"));
const worker = path.resolve(args.worker ?? path.join(repoRoot, "target/release/autov-worker.exe"));
const coreHost = path.resolve(args["core-host"] ?? path.join(repoRoot, "target/release/autov-core-host.exe"));
const ffmpeg = path.resolve(args.ffmpeg ?? process.env.AUTOV_FFMPEG ?? "");
const ffprobe = path.resolve(args.ffprobe ?? process.env.AUTOV_FFPROBE ?? "");
const fontPath = path.resolve(args["font-path"] ?? "C:\\Windows\\Fonts\\NotoSansSC-VF.ttf");
const fontFamily = args["font-family"] ?? "Noto Sans SC";
const nodePty = path.resolve(args["node-pty"] ?? path.join(repoRoot, "target/g05-pty/node_modules/node-pty"));
const ptyRunner = path.join(repoRoot, "experiments/s11_5/pty-run.cjs");
const actor = "scenario-kit-verifier";
const exampleActor = "scenario-kit-example";
const licenseFile = path.join(repoRoot, "LICENSE");

const env = {
  ...process.env,
  AUTOV_WORKSPACE: workspace,
  AUTOV_WORKER: worker,
  AUTOV_FFMPEG: ffmpeg,
  AUTOV_FFPROBE: ffprobe,
  AUTOV_NO_AUTOSTART: "1",
  G05_NODE_PTY: nodePty,
};

const kitDefs = [
  {
    id: "tech-training",
    displayName: "技术知识/培训解说 ScenarioKit",
    packId: "kit-base-v092-tech-training",
    componentId: "training-card",
    recipeId: "recipe.base-v092.tech-training",
    recipeFile: "recipes/tech-training-recipe.json",
    skillId: "skill.base-v092.tech-training",
    skillContent: "skills/tech-training-playbook.md",
    skillSbom: "skills/tech-training.sbom.json",
    skillRecord: "skills/skill-base-v092-tech-training.install-record.json",
    scenarioTag: "tech-training",
    requiredInput: "training-brief",
    knowledgeRef: "knowledge-base-v092-tech-guide",
    ruleRef: "rule-base-v092-tech-check",
    initialSlots: {
      title: { kind: "text", text: "培训解说：先写清学习问题" },
      body: {
        kind: "text",
        text: "用一个可检验的问题开场，再给直观解释，最后说明如何验证理解。",
      },
      emphasis: { kind: "number", value: 1200.0 },
    },
    modifiedSlots: {
      title: { kind: "text", text: "培训解说：用例子验证理解" },
      emphasis: { kind: "number", value: 760.0 },
    },
    baselineSample: "tech-training-baseline.mp4",
    modifiedSample: "tech-training-modified.mp4",
    reviewRef: "review:base-v092-tech-training-kit-2027-01-01",
  },
  {
    id: "product-solution",
    displayName: "企业产品/解决方案介绍 ScenarioKit",
    packId: "kit-base-v092-product-solution",
    componentId: "solution-card",
    recipeId: "recipe.base-v092.product-solution",
    recipeFile: "recipes/product-solution-recipe.json",
    skillId: "skill.base-v092.product-solution",
    skillContent: "skills/product-solution-playbook.md",
    skillSbom: "skills/product-solution.sbom.json",
    skillRecord: "skills/skill-base-v092-product-solution.install-record.json",
    scenarioTag: "product-solution",
    requiredInput: "product-brief",
    knowledgeRef: "knowledge-base-v092-product-guide",
    ruleRef: "rule-base-v092-product-check",
    initialSlots: {
      title: { kind: "text", text: "产品方案：把复杂流程讲清楚" },
      value: { kind: "text", text: "让团队先看懂客户问题，再看到可验证的价值。" },
      proof: { kind: "text", text: "示例数据，待核查；无客户 Logo。" },
      emphasis: { kind: "number", value: 1100.0 },
    },
    modifiedSlots: {
      title: { kind: "text", text: "产品方案：从客户问题到证据" },
      value: { kind: "text", text: "让客户先理解问题与能力，再核查证据。" },
      proof: { kind: "text", text: "示意/待核查：不得当作真实客户结果。" },
      emphasis: { kind: "number", value: 760.0 },
    },
    baselineSample: "product-solution-baseline.mp4",
    modifiedSample: "product-solution-modified.mp4",
    reviewRef: "review:base-v092-product-solution-kit-2027-01-01",
  },
  {
    id: "course-clips",
    displayName: "课程/长视频切片 ScenarioKit",
    packId: "kit-base-v092-course-clips",
    componentId: "course-clip-card",
    recipeId: "recipe.base-v092.course-clip",
    recipeFile: "recipes/course-clip-recipe.json",
    skillId: "skill.base-v092.course-clip",
    skillContent: "skills/course-clip-playbook.md",
    skillSbom: "skills/course-clip.sbom.json",
    skillRecord: "skills/skill-base-v092-course-clip.install-record.json",
    scenarioTag: "course-clips",
    requiredInput: "course-segment",
    knowledgeRef: "knowledge-base-v092-course-guide",
    ruleRef: "rule-base-v092-course-check",
    initialSlots: {
      title: { kind: "text", text: "课程切片：先看现象再拆结构" },
      caption: { kind: "text", text: "作者字幕：先看现象，再拆解关键结构。" },
      timecode: { kind: "text", text: "00:01.600–00:02.800" },
      emphasis: { kind: "number", value: 1000.0 },
    },
    modifiedSlots: {
      title: { kind: "text", text: "课程切片：用例子验证理解" },
      caption: { kind: "text", text: "作者字幕：用一个例子验证理解。" },
      timecode: { kind: "text", text: "00:03.000–00:04.200" },
      emphasis: { kind: "number", value: 760.0 },
    },
    baselineSample: "course-clip-card-baseline.mp4",
    modifiedSample: "course-clip-card-modified.mp4",
    reviewRef: "review:base-v092-course-clips-kit-2027-01-01",
  },
];

const evidence = {
  schema: "autov.s11_5.scenario-kit-verification.v1",
  date: new Date().toISOString().slice(0, 10),
  taskRef: "build-base-v092#11.5",
  status: "running",
  runId,
  workspace,
  inputs: {},
  registrations: {},
  kits: {},
  courseMediaOp: null,
  anomalies: [],
};

function sha256File(file) {
  return crypto.createHash("sha256").update(fs.readFileSync(file)).digest("hex");
}

function relativePath(file) {
  const rel = path.relative(repoRoot, file);
  return rel.startsWith("..") ? file : rel.split(path.sep).join("/");
}

function stripAnsi(text) {
  return text
    .replace(/\u001b\[[0-9;?]*[ -/]*[@-~]/g, "")
    .replace(/\u001b\][^\u0007]*(?:\u0007|\u001b\\)/g, "");
}

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function runCommand(command, commandArgs, options = {}) {
  const result = spawnSync(command, commandArgs, {
    encoding: "utf8",
    env: { ...env, ...(options.env ?? {}) },
    input: options.input,
    timeout: options.timeout ?? 600_000,
    maxBuffer: 64 * 1024 * 1024,
    windowsHide: true,
  });
  if (result.error) throw new Error(`${command} could not run: ${result.error.message}`);
  if (!options.allowFailure && result.status !== 0) {
    throw new Error(
      `${command} exited ${result.status}: ${(result.stderr || result.stdout || "").slice(-2500)}`,
    );
  }
  return result;
}

function parseJson(result, label) {
  try {
    return JSON.parse(result.stdout.trim());
  } catch (error) {
    throw new Error(`${label} did not return JSON: ${error.message}; ${result.stdout.slice(0, 1000)}; ${result.stderr.slice(0, 1000)}`);
  }
}

function runAutov(commandArgs, options = {}) {
  return parseJson(
    runCommand(autov, ["--workspace", workspace, ...commandArgs], options),
    `autov ${commandArgs.slice(0, 2).join(" ")}`,
  );
}

function approve(commandArgs) {
  const result = runCommand(
    process.execPath,
    [ptyRunner, approveExe, "--workspace", workspace, ...commandArgs],
    { timeout: 120_000 },
  );
  const plain = stripAnsi(`${result.stdout}\n${result.stderr}`);
  assert(
    plain.includes("Registered ") || plain.includes("Import plan:") || plain.includes("Host skill "),
    `approval did not complete: ${plain.slice(-2000)}`,
  );
  return plain;
}

function mcpCall(toolName, toolArgs) {
  const input = `${[
    { jsonrpc: "2.0", id: 1, method: "initialize", params: { protocolVersion: "2025-06-18" } },
    { jsonrpc: "2.0", method: "notifications/initialized" },
    { jsonrpc: "2.0", id: 2, method: "tools/call", params: { name: toolName, arguments: toolArgs } },
  ]
    .map((item) => JSON.stringify(item))
    .join("\n")}\n`;
  const result = runCommand(mcp, ["--workspace", workspace], { input, timeout: 120_000 });
  const responses = result.stdout
    .split(/\r?\n/)
    .filter((line) => line.trim())
    .map((line) => JSON.parse(line));
  const response = responses.find((item) => item.id === 2);
  assert(response, `no MCP response for ${toolName}`);
  assert(!response.error, `MCP error for ${toolName}: ${JSON.stringify(response.error)}`);
  assert(!response.result?.isError, `MCP tool failed for ${toolName}: ${JSON.stringify(response.result)}`);
  return response.result.structuredContent?.data;
}

async function startCoreHost() {
  const child = spawn(coreHost, ["--workspace", workspace], {
    env,
    stdio: "ignore",
    windowsHide: true,
  });
  const deadline = Date.now() + 30_000;
  while (Date.now() < deadline) {
    if (child.exitCode !== null) throw new Error(`autov-core-host exited ${child.exitCode}`);
    try {
      const probe = runCommand(autov, ["--workspace", workspace, "info"], {
        allowFailure: true,
        timeout: 5000,
      });
      if (probe.status === 0) return child;
    } catch {
      // starting
    }
    await sleep(300);
  }
  throw new Error("autov-core-host did not become ready");
}

async function stopCoreHost(child) {
  if (!child || child.exitCode !== null) return;
  child.kill();
  for (let attempt = 0; attempt < 20 && child.exitCode === null; attempt += 1) await sleep(100);
  if (child.exitCode === null) {
    spawnSync("taskkill", ["/pid", String(child.pid), "/T", "/F"], { stdio: "ignore" });
    await sleep(300);
  }
}

function runFfprobe(file) {
  return parseJson(
    runCommand(ffprobe, [
      "-v",
      "error",
      "-show_entries",
      "format=duration,size,format_name:stream=index,codec_type,codec_name,width,height,r_frame_rate,nb_frames,sample_rate,channels",
      "-of",
      "json",
      file,
    ]),
    "ffprobe",
  );
}

function renderedVideoPath(jobResultContent, label) {
  const artifact = jobResultContent.artifacts?.find(
    (item) =>
      item.artifact?.media_type === "video/mp4" ||
      item.artifact?.kind === "rendered_video",
  );
  assert(artifact, `${label} produced no rendered_video artifact`);
  const file = artifact.path.replace(/^\\\\\?\\/, "");
  assert(fs.existsSync(file), `${label} artifact path missing: ${file}`);
  return { file, artifact: artifact.artifact, path: artifact.path };
}

function exactSlots(slots) {
  return Object.entries(slots).map(([slot_name, value]) => ({ slot_name, value }));
}

function renderRevision(kit, projectId, revisionId, key) {
  const response = runAutov([
    "render",
    "--project",
    projectId,
    "--revision",
    revisionId,
    "--fps",
    "30",
    "--font",
    `${fontFamily}=${fontPath}`,
    "--key",
    key,
  ]);
  const content = response.content;
  assert(content?.job?.state === "succeeded", `${kit.id} render did not succeed`);
  const artifact = content.artifacts?.find((item) => item.artifact.media_type === "video/mp4");
  assert(artifact, `${kit.id} render produced no MP4`);
  const file = artifact.path.replace(/^\\\\\?\\/, "");
  assert(fs.existsSync(file), `${kit.id} sample missing: ${file}`);
  const probe = runFfprobe(file);
  assert(
    probe.streams?.some((stream) => stream.codec_type === "video" && stream.nb_frames === "180"),
    `${kit.id} sample is not 180 frames`,
  );
  return {
    jobId: content.job.job_id,
    planId: content.job.plan_id,
    planHash: content.job.plan_hash,
    revisionId,
    artifactId: artifact.artifact.artifact_id,
    contentHash: artifact.artifact.content_hash,
    bytes: artifact.artifact.byte_len,
    path: file,
    ffprobe: probe,
  };
}

function buildSamples(kit) {
  const projectId = `kit-${kit.id}-${runId}`;
  const created = runAutov([
    "project",
    "create",
    "--name",
    `${kit.displayName} verification`,
    "--id",
    projectId,
    "--actor",
    actor,
  ]);
  const baseRevision = runAutov(["project", "get", projectId]).content.head_revision_id;
  const plan = mcpCall("plan_recipe", {
    workspace_id: "default",
    project_id: projectId,
    actor_id: actor,
    base_revision_id: baseRevision,
    scenario_tags: [kit.scenarioTag],
    available_inputs: [kit.requiredInput],
    available_features: ["2d"],
    slot_assignments: exactSlots(kit.initialSlots).map(({ slot_name, value }) => ({
      pack_id: "pack-base-v092-components",
      version: "1.0.0",
      component_id: kit.componentId,
      slot_name,
      value,
    })),
    branch_selections: [],
  });
  const preview = plan.content?.proposal;
  assert(preview, `${kit.id} plan_recipe returned no proposal`);
  const proposal = preview.proposal;
  assert(preview.recipe_id === kit.recipeId, `${kit.id} selected unexpected recipe ${preview.recipe_id}`);
  runAutov([
    "proposal",
    "adopt",
    proposal.proposal_id,
    "--project",
    projectId,
    "--base",
    baseRevision,
    "--key",
    `kit-${kit.id}-${runId}-adopt`,
    "--actor",
    actor,
  ]);
  const baseHead = runAutov(["project", "get", projectId]).content.head_revision_id;
  const baseline = renderRevision(kit, projectId, baseHead, `kit-${kit.id}-${runId}-base`);

  const baselineRevision = runAutov(["revision", "get", baseHead]).content;
  const instance = baselineRevision.composition.components.find(
    (component) => component.component_id === kit.componentId,
  );
  assert(instance, `${kit.id} baseline revision has no component instance`);
  const commands = Object.entries(kit.modifiedSlots).map(([slot_name, value]) => ({
    command: "set_component_slot",
    instance_id: instance.instance_id,
    slot_name,
    value,
  }));
  const commandsFile = path.join(workspace, `kit-${kit.id}-edit-${runId}.json`);
  fs.writeFileSync(commandsFile, `${JSON.stringify(commands, null, 2)}\n`, "utf8");
  runAutov([
    "apply",
    "--project",
    projectId,
    "--commands",
    commandsFile,
    "--base",
    baseHead,
    "--key",
    `kit-${kit.id}-${runId}-edit`,
    "--actor",
    actor,
  ]);
  const modifiedHead = runAutov(["project", "get", projectId]).content.head_revision_id;
  assert(modifiedHead !== baseHead, `${kit.id} parameter edit created no new revision`);
  const modified = renderRevision(kit, projectId, modifiedHead, `kit-${kit.id}-${runId}-modified`);
  assert(modified.contentHash !== baseline.contentHash, `${kit.id} parameter edit did not change sample`);

  fs.mkdirSync(samplesDir, { recursive: true });
  const baselineTarget = path.join(samplesDir, kit.baselineSample);
  const modifiedTarget = path.join(samplesDir, kit.modifiedSample);
  fs.copyFileSync(baseline.path, baselineTarget);
  fs.copyFileSync(modified.path, modifiedTarget);
  return {
    projectId,
    baseRevision,
    recipeId: preview.recipe_id,
    recipeVersion: preview.recipe_version,
    recipeHash: preview.recipe_hash,
    proposalId: proposal.proposal_id,
    baselineRevision: baseHead,
    modifiedRevision: modifiedHead,
    baseline: { ...baseline, samplePath: relativePath(baselineTarget), sampleSha256: sha256File(baselineTarget) },
    modified: { ...modified, samplePath: relativePath(modifiedTarget), sampleSha256: sha256File(modifiedTarget) },
    parameterChanges: Object.fromEntries(
      Object.entries(kit.modifiedSlots).map(([slot, value]) => [slot, value]),
    ),
    commands: relativePath(commandsFile),
    componentInstanceId: instance.instance_id,
  };
}

function importExample(sampleRelative, key, absolute = false) {
  const samplePath = absolute ? path.resolve(sampleRelative) : path.join(packRoot, sampleRelative);
  const plain = approve([
    "import-file",
    "--path",
    samplePath,
    "--purpose",
    "import_for_editing",
    "--max-bytes",
    "5000000",
    "--declarant",
    exampleActor,
    "--acquired-at-ms",
    "1798761600000",
  ]);
  const match = plain.match(/Import plan:\s*(plan-[a-z0-9]+)/);
  assert(match, `no import plan for ${sampleRelative}`);
  const planId = match[1];
  const job = runAutov([
    "start",
    "--plan",
    planId,
    "--actor",
    exampleActor,
    "--key",
    `base-v092-${key}-example`,
  ]);
  assert(job.content?.job?.state === "succeeded", `example import failed: ${sampleRelative}`);
  const report = job.content.import_report;
  assert(report, `example import has no report: ${sampleRelative}`);
  assert(report.media_type === "video/mp4", `example is not MP4: ${sampleRelative}`);
  assert(report.rights?.use_right !== "unknown", `example rights not declared: ${sampleRelative}`);
  return {
    samplePath: sampleRelative,
    assetId: report.asset_id,
    contentHash: report.content_hash,
    mediaType: report.media_type,
    bytes: report.byte_len,
    rights: report.rights,
    importJobId: job.content.job.job_id,
    importPlanId: planId,
  };
}

function buildCourseMediaOp() {
  const lessonPath = path.join(repoRoot, "examples/golden-b/lesson.mp4");
  const lesson = fs.readFileSync(lessonPath);
  const cutPath = path.join(workspace, "course-clip-real-cut.mp4");
  const cutRequest = {
    operation: "cut",
    request: {
      source: {
        path: lessonPath,
        content_hash: crypto.createHash("sha256").update(lesson).digest("hex"),
        byte_len: lesson.length,
      },
      output_path: cutPath,
      interval: {
        start: { ticks: 1500, timebase_num: 1, timebase_den: 1000 },
        end: { ticks: 4300, timebase_num: 1, timebase_den: 1000 },
      },
      fps: { num: 30, den: 1 },
      video_codec: "libopenh264",
      mode: "reencode_exact",
      preserve_audio: true,
    },
  };
  const cutPlanResponse = mcpCall("create_media_op_plan", { request: cutRequest });
  const cutPlanId = cutPlanResponse?.content?.plan_id ?? cutPlanResponse?.plan_id;
  assert(cutPlanId, `no cut plan id: ${JSON.stringify(cutPlanResponse).slice(0, 500)}`);
  const cutStart = runAutov([
    "start",
    "--plan",
    cutPlanId,
    "--actor",
    actor,
    "--key",
    `kit-course-${runId}-cut`,
  ]);
  assert(cutStart.content?.job?.state === "succeeded", "course MediaOp Cut did not succeed");
  const cutOutput = renderedVideoPath(cutStart.content, "course MediaOp Cut");
  const cutFile = cutOutput.file;
  const cutProbe = runFfprobe(cutFile);
  assert(cutProbe.streams?.some((s) => s.codec_type === "video"), "cut has no video");
  assert(cutProbe.streams?.some((s) => s.codec_type === "audio"), "cut has no audio");
  const cutBytes = fs.readFileSync(cutFile);
  const subtitleRequestedPath = path.join(workspace, "course-clip-real-cut-subtitled.mp4");
  const subtitleRequest = {
    operation: "subtitle",
    request: {
      source: {
        path: cutFile,
        content_hash: crypto.createHash("sha256").update(cutBytes).digest("hex"),
        byte_len: cutBytes.length,
      },
      output_path: subtitleRequestedPath,
      fps: { num: 30, den: 1 },
      video_codec: "libopenh264",
      font_path: "C:/Windows/Fonts/NotoSansSC-VF.ttf",
      font_size_px: 14,
      safe_bottom_margin_px: 12,
      cues: [
        { start_ms: 100, end_ms: 1300, text: "第二句：先看现象，再拆解关键结构。" },
        { start_ms: 1500, end_ms: 2700, text: "第三句：用一个例子验证理解。" },
      ],
      preserve_audio: true,
    },
  };
  const subtitlePlanResponse = mcpCall("create_media_op_plan", { request: subtitleRequest });
  const subtitlePlanId =
    subtitlePlanResponse?.content?.plan_id ?? subtitlePlanResponse?.plan_id;
  assert(subtitlePlanId, "no subtitle plan id");
  const subtitleStart = runAutov([
    "start",
    "--plan",
    subtitlePlanId,
    "--actor",
    actor,
    "--key",
    `kit-course-${runId}-subtitle`,
  ]);
  assert(subtitleStart.content?.job?.state === "succeeded", "course MediaOp Subtitle did not succeed");
  const subtitleOutput = renderedVideoPath(subtitleStart.content, "course MediaOp Subtitle");
  const subtitlePath = subtitleOutput.file;
  const subtitleProbe = runFfprobe(subtitlePath);
  assert(subtitleProbe.streams?.some((s) => s.codec_type === "video"), "subtitled output has no video");
  assert(subtitleProbe.streams?.some((s) => s.codec_type === "audio"), "subtitled output has no audio");

  fs.mkdirSync(samplesDir, { recursive: true });
  const sampleTarget = path.join(samplesDir, "course-clip-real-cut-subtitled.mp4");
  fs.copyFileSync(subtitlePath, sampleTarget);
  return {
    source: {
      path: relativePath(lessonPath),
      sha256: crypto.createHash("sha256").update(lesson).digest("hex"),
      bytes: lesson.length,
    },
    cut: {
      planId: cutPlanId,
      jobId: cutStart.content.job.job_id,
      requestedOutputPath: cutPath,
      artifactPath: cutFile,
      artifact: cutOutput.artifact,
      sha256: crypto.createHash("sha256").update(cutBytes).digest("hex"),
      ffprobe: cutProbe,
    },
    subtitle: {
      planId: subtitlePlanId,
      jobId: subtitleStart.content.job.job_id,
      requestedOutputPath: subtitleRequestedPath,
      artifactPath: subtitlePath,
      artifact: subtitleOutput.artifact,
      file: subtitlePath,
      samplePath: relativePath(sampleTarget),
      sha256: sha256File(sampleTarget),
      ffprobe: subtitleProbe,
      cues: subtitleRequest.request.cues,
    },
    boundary:
      "真实 MediaOp Cut/Subtitle 样片；Production SourceClip/AcceptanceReport/正式 9.5 交付未闭环，本证据不宣称 9.5 完成。",
  };
}

function packageKits() {
  const results = {};
  for (const kit of kitDefs) {
    const sampleImports = [];
    const sampleFiles = [kit.baselineSample, kit.modifiedSample];
    if (kit.id === "course-clips") sampleFiles.push("course-clip-real-cut-subtitled.mp4");
    for (const sample of sampleFiles) {
      const key = path.basename(sample, ".mp4");
      const imported = importExample(path.join("samples", sample), key);
      sampleImports.push(imported);
    }
    if (kit.id === "course-clips") {
      sampleImports.push(
        importExample(
          path.join(repoRoot, "examples/golden-b/lesson.mp4"),
          "course-source-lesson",
          true,
        ),
      );
    }

    const manifest = {
      schema_version: 1,
      pack_id: kit.packId,
      version: "1.0.0",
      license: {
        identifier: "Apache-2.0",
        notice: "Base V0.9.6 ScenarioKit; self-authored content, not a claim about any customer product facts.",
      },
      allowed_features: ["2d"],
      templates: [],
      components: [
        {
          pack_id: "pack-base-v092-components",
          version: "1.0.0",
          component_id: kit.componentId,
        },
      ],
      knowledge_refs: [kit.knowledgeRef],
      skills: [{ skill_id: kit.skillId, version: "1.0.0" }],
      recipes: [{ recipe_id: kit.recipeId, version: "1.0.0" }],
      review_rule_refs: [kit.ruleRef],
      examples: sampleImports.map(({ assetId, contentHash }) => ({
        asset_id: assetId,
        content_hash: contentHash,
      })),
    };
    fs.mkdirSync(kitDir, { recursive: true });
    const manifestPath = path.join(kitDir, `${kit.id}-kit.json`);
    fs.writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`, "utf8");
    const registration = approve([
      "pack-document-register",
      "--kind",
      "scenario-kit",
      "--path",
      manifestPath,
      "--review-ref",
      kit.reviewRef,
    ]);
    const registrationLine =
      registration.split(/\r?\n/).find((line) => line.includes("Registered scenario_kit")) ?? null;
    results[kit.id] = {
      packId: kit.packId,
      version: "1.0.0",
      manifestPath: relativePath(manifestPath),
      manifestSha256: sha256File(manifestPath),
      reviewRef: kit.reviewRef,
      registrationLine,
      examples: sampleImports,
      components: manifest.components,
      recipes: manifest.recipes,
      skills: manifest.skills,
      knowledge_refs: manifest.knowledge_refs,
      review_rule_refs: manifest.review_rule_refs,
    };
  }
  return results;
}

let hostForCleanup = null;
try {
  for (const file of [
    autov,
    approveExe,
    mcp,
    worker,
    coreHost,
    ffmpeg,
    ffprobe,
    licenseFile,
    path.join(repoRoot, "packs/base-v092/components/component-pack.json"),
    path.join(repoRoot, "packs/base-v092/knowledge/knowledge-pack.json"),
  ]) {
    assert(fs.existsSync(file), `required file missing: ${file}`);
  }
  fs.mkdirSync(workspace, { recursive: true });
  fs.mkdirSync(artifactDir, { recursive: true });
  evidence.inputs = {
    componentPack: {
      path: relativePath(path.join(packRoot, "components/component-pack.json")),
      sha256: sha256File(path.join(packRoot, "components/component-pack.json")),
    },
    knowledgePack: {
      path: relativePath(path.join(packRoot, "knowledge/knowledge-pack.json")),
      sha256: sha256File(path.join(packRoot, "knowledge/knowledge-pack.json")),
    },
    recipes: kitDefs.map((kit) => ({
      id: kit.recipeId,
      path: relativePath(path.join(packRoot, kit.recipeFile)),
      sha256: sha256File(path.join(packRoot, kit.recipeFile)),
    })),
    skills: kitDefs.map((kit) => ({
      id: kit.skillId,
      contentPath: relativePath(path.join(packRoot, kit.skillContent)),
      contentSha256: sha256File(path.join(packRoot, kit.skillContent)),
      sbomPath: relativePath(path.join(packRoot, kit.skillSbom)),
      sbomSha256: sha256File(path.join(packRoot, kit.skillSbom)),
      recordPath: relativePath(path.join(packRoot, kit.skillRecord)),
    })),
    lesson: {
      path: relativePath(path.join(repoRoot, "examples/golden-b/lesson.mp4")),
      sha256: sha256File(path.join(repoRoot, "examples/golden-b/lesson.mp4")),
    },
    font: { family: fontFamily, path: fontPath, sha256: sha256File(fontPath) },
  };

  hostForCleanup = await startCoreHost();

  const componentRegistration = approve([
    "component-pack-register",
    "--path",
    path.join(packRoot, "components/component-pack.json"),
    "--review-ref",
    "review:base-v092-components-2027-01-01",
  ]);
  evidence.registrations.componentPack = {
    reviewRef: "review:base-v092-components-2027-01-01",
    line: componentRegistration.split(/\r?\n/).find((line) => line.includes("Registered component pack")) ?? null,
  };
  await Promise.all([
    (async () => {
      for (const kit of kitDefs) {
        const out = approve([
          "pack-document-register",
          "--kind",
          "recipe",
          "--path",
          path.join(packRoot, kit.recipeFile),
          "--review-ref",
          `review:base-v092-recipe-${kit.id}-2027-01-01`,
        ]);
        evidence.registrations[`recipe:${kit.id}`] = out
          .split(/\r?\n/)
          .find((line) => line.includes("Registered recipe")) ?? null;
      }
    })(),
    (async () => {
      const out = approve([
        "knowledge-register",
        "--path",
        path.join(packRoot, "knowledge/knowledge-pack.json"),
        "--declarant",
        "base-v092-scenario-kits",
      ]);
      evidence.registrations.knowledge = out
        .split(/\r?\n/)
        .filter((line) => line.startsWith("Registered knowledge:"))
        .map((line) => line.trim());
    })(),
    (async () => {
      for (const kit of kitDefs) {
        const out = approve([
          "host-skill-install",
          "--record",
          path.join(packRoot, kit.skillRecord),
          "--content-file",
          path.join(packRoot, kit.skillContent),
          "--license-file",
          licenseFile,
          "--sbom-file",
          path.join(packRoot, kit.skillSbom),
        ]);
        evidence.registrations[`skill:${kit.id}`] = out
          .split(/\r?\n/)
          .find((line) => line.includes("lifecycle=")) ?? null;
      }
    })(),
  ]);

  evidence.kits = {};
  for (const kit of kitDefs) {
    const sampleResult = buildSamples(kit);
    evidence.kits[kit.id] = { sampleResult };
  }
  evidence.courseMediaOp = buildCourseMediaOp();
  const packaged = packageKits();
  for (const kit of kitDefs) {
    evidence.kits[kit.id] = { ...evidence.kits[kit.id], ...packaged[kit.id] };
    evidence.kits[kit.id].sampleResult = evidence.kits[kit.id].sampleResult;
  }
  evidence.status = "passed";
} catch (error) {
  evidence.status = "failed";
  evidence.failure = {
    message: error instanceof Error ? error.message : String(error),
    stack: error instanceof Error ? error.stack : null,
  };
} finally {
  await stopCoreHost(hostForCleanup);
  fs.mkdirSync(path.dirname(outFile), { recursive: true });
  fs.writeFileSync(outFile, `${JSON.stringify(evidence, null, 2)}\n`, "utf8");
}
console.log(JSON.stringify({ status: evidence.status, out: outFile, workspace }));
if (evidence.status !== "passed") process.exitCode = 1;
