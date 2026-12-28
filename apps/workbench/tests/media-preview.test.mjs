import test from "node:test";
import assert from "node:assert/strict";
import { createMediaUrl, isContentHash } from "../src/media-url.mjs";
import {
  mediaPreviewKind,
  appendMediaPreview,
} from "../src/components/media-preview.mjs";

class Node {
  constructor(tag) {
    this.tagName = tag;
    this.attributes = new Map();
    this.children = [];
  }
  setAttribute(name, value) {
    this.attributes.set(name, String(value));
  }
  append(...children) {
    this.children.push(...children);
  }
}

test("media URL only accepts 64-char lowercase content hashes from Tauri converter", () => {
  const hash = "a".repeat(64);
  const mediaUrl = createMediaUrl(
    (path, protocol) => `${protocol}://localhost/${path}`,
  );
  assert.equal(isContentHash(hash), true);
  assert.equal(isContentHash("../autov.db"), false);
  assert.equal(isContentHash("A".repeat(64)), false);
  assert.equal(mediaUrl(hash), `autov-media://localhost/${hash}`);
  assert.equal(mediaUrl("../secret"), null);
  assert.equal(createMediaUrl(undefined)(hash), null);
});

test("media preview renders real image and video nodes only for allowed types", () => {
  const document = { createElement: (tag) => new Node(tag) };
  const copy = (key) => key;
  const hash = "b".repeat(64);
  const mediaUrl = (value) =>
    value === hash ? `http://autov-media.localhost/${hash}` : null;
  assert.equal(mediaPreviewKind("image/png"), "img");
  assert.equal(mediaPreviewKind("video/mp4"), "video");
  assert.equal(mediaPreviewKind("image/svg+xml"), null);
  const imgParent = new Node("div");
  assert.equal(
    appendMediaPreview(imgParent, {
      document,
      copy,
      mediaType: "image/png",
      contentHash: hash,
      mediaUrl,
    }),
    true,
  );
  assert.equal(imgParent.children[0].tagName, "img");
  assert.equal(
    imgParent.children[0].src,
    `http://autov-media.localhost/${hash}`,
  );
  assert.equal(imgParent.children[0].alt, "materials.previewAlt");
  const videoParent = new Node("div");
  assert.equal(
    appendMediaPreview(videoParent, {
      document,
      copy,
      mediaType: "video/mp4",
      contentHash: hash,
      mediaUrl,
    }),
    true,
  );
  assert.equal(videoParent.children[0].tagName, "video");
  assert.equal(videoParent.children[0].controls, true);
  const rejectedParent = new Node("div");
  assert.equal(
    appendMediaPreview(rejectedParent, {
      document,
      copy,
      mediaType: "image/svg+xml",
      contentHash: hash,
      mediaUrl,
    }),
    false,
  );
  assert.equal(rejectedParent.children.length, 0);
});
