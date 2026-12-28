import { readdirSync, readFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { extname, join, relative, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const directories = ["src", "tests"];
const files = [];

function collect(directory) {
  for (const entry of readdirSync(directory, { withFileTypes: true })) {
    const path = join(directory, entry.name);
    if (entry.isDirectory()) collect(path);
    else if (extname(entry.name) === ".mjs") files.push(path);
  }
}

for (const directory of directories) collect(join(root, directory));

const failures = [];
const forbidden = [
  [/(?:^|[\s,(])(?:[A-Za-z_$][\w$]*)\s*:\s*any\b/, "TypeScript any annotation"],
  [/\bas\s+any\b/, "TypeScript any assertion"],
  [/@ts-(?:ignore|nocheck)\b/, "TypeScript suppression comment"],
  [/\b(?:eval|new\s+Function)\s*\(/, "dynamic code execution"],
  [/\b(?:innerHTML|outerHTML)\s*=/, "HTML string sink"],
  [/\binsertAdjacentHTML\s*\(/, "HTML string sink"],
  [/\bXMLHttpRequest\b/, "direct browser request API"],
  [/\bfetch\s*\(/, "direct fetch instead of Host bridge"],
];

for (const file of files) {
  const short = relative(root, file);
  const check = spawnSync(process.execPath, ["--check", file], {
    encoding: "utf8",
  });
  if (check.status !== 0) {
    failures.push(`${short}: syntax check failed\n${check.stderr.trim()}`);
  }
  const text = readFileSync(file, "utf8");
  for (const [pattern, label] of forbidden) {
    const match = pattern.exec(text);
    if (match) {
      const line = text.slice(0, match.index).split("\n").length;
      failures.push(`${short}:${line}: ${label}`);
    }
  }
  if (short.startsWith("src/") && /from\s+["']node:/.test(text)) {
    failures.push(`${short}: node builtin import in browser-facing src`);
  }
}

if (failures.length > 0) {
  for (const failure of failures) console.error(failure);
  process.exit(1);
}

console.log(`workbench source audit: ${files.length} mjs files passed`);
