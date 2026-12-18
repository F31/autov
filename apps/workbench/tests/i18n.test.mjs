import test from "node:test";
import assert from "node:assert/strict";
import { SUPPORTED_LOCALES, messageKeys, t } from "../src/i18n.mjs";

test("all supported locales define the same message keys", () => {
  const reference = messageKeys("zh-CN");
  assert.ok(reference.length > 20);
  for (const locale of SUPPORTED_LOCALES) {
    assert.deepEqual(messageKeys(locale), reference, `${locale} message keys differ`);
  }
});

test("interpolation and fallback work for both locales", () => {
  assert.equal(t("zh-CN", "editor.revision", { number: 4 }), "Revision 4");
  assert.equal(t("en", "drafts.count", { count: 2 }), "2 drafts");
  assert.equal(t("en", "unknown.key"), "unknown.key");
  assert.equal(t("zh-CN", "selection.none"), "未选择对象");
});
