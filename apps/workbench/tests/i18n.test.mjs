import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { SUPPORTED_LOCALES, messageKeys, t } from "../src/i18n.mjs";

const sourceRoot = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../src",
);

function sourceFiles(dir) {
  const files = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) files.push(...sourceFiles(full));
    else if (entry.name.endsWith(".mjs")) files.push(full);
  }
  return files;
}

test("all supported locales define the same message keys", () => {
  const reference = messageKeys("zh-CN");
  assert.ok(reference.length > 20);
  for (const locale of SUPPORTED_LOCALES) {
    assert.deepEqual(
      messageKeys(locale),
      reference,
      `${locale} message keys differ`,
    );
  }
});

test("interpolation and fallback work for both locales", () => {
  assert.equal(t("zh-CN", "editor.revision", { number: 4 }), "版本 v4");
  assert.equal(t("en", "editor.revision", { number: 4 }), "Revision 4");
  assert.equal(t("en", "drafts.count", { count: 2 }), "2 drafts");
  assert.equal(t("en", "unknown.key"), "unknown.key");
  assert.equal(t("zh-CN", "selection.none"), "未选择对象");
});

test("static copy/t references exist in both locale tables", () => {
  const known = new Set(messageKeys("zh-CN"));
  const missing = [];
  for (const file of sourceFiles(sourceRoot)) {
    const text = fs.readFileSync(file, "utf8");
    const pattern =
      /\b(?:copy|t)\(\s*(?:[A-Za-z0-9_.]+\s*,\s*)?"([a-zA-Z0-9_.]+)"/g;
    for (const match of text.matchAll(pattern)) {
      if (!known.has(match[1]))
        missing.push(`${match[1]} (${path.relative(sourceRoot, file)})`);
    }
  }
  assert.deepEqual(missing, []);
});
