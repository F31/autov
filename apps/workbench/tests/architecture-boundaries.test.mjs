import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const sourceRoot = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../src",
);

function sourceFiles(directory) {
  return fs.readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const fullPath = path.join(directory, entry.name);
    return entry.isDirectory()
      ? sourceFiles(fullPath)
      : fullPath.endsWith(".mjs")
        ? [fullPath]
        : [];
  });
}

test("view components and pages do not access Host bridges or invoke commands directly", () => {
  for (const file of sourceFiles(sourceRoot)) {
    const relative = path.relative(sourceRoot, file).replace(/\\/g, "/");
    if (!relative.startsWith("components/") && !relative.startsWith("pages/"))
      continue;
    const source = fs.readFileSync(file, "utf8");
    assert.equal(
      /\bbridge\.|__TAURI|createTauriBridge|\binvoke\(/.test(source),
      false,
      relative,
    );
  }
});

test("DOM element factory exists only in shared dom module", () => {
  const files = sourceFiles(sourceRoot).filter(
    (file) => !file.endsWith(`${path.sep}dom.mjs`),
  );
  for (const file of files) {
    const source = fs.readFileSync(file, "utf8");
    assert.equal(
      /function element\(document, tag, text = ""\)/.test(source),
      false,
      path.basename(file),
    );
  }
  assert.equal(fs.existsSync(path.join(sourceRoot, "dom.mjs")), true);
});
