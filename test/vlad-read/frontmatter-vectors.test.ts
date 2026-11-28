import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import * as yaml from "yaml";
import { fastFrontmatter } from "../../src/kb/frontmatter-fast.js";
// @ts-expect-error — düz .mjs üretici (tip bildirimi yok)
import { buildVectors, renderVectors, VECTORS_FILE } from "./gen-frontmatter-vectors.mjs";

// T20261128-22: Rust frontmatter testi (native/vlad-read/src/frontmatter.rs) bu dosyayı okur; TS hızlı yolu ya da yaml
// sürümü değişince dosya bayatlar ve bu test kırılır → `npm run build && node test/vlad-read/gen-frontmatter-vectors.mjs`.
describe("vlad-read frontmatter vektörleri", () => {
  it("dosya güncel (TS hızlı yol + yaml ile yeniden üretilince aynı)", () => {
    const want = renderVectors(buildVectors(fastFrontmatter, yaml));
    expect(readFileSync(VECTORS_FILE, "utf8") === want, "vektör dosyası bayat: üreticiyi çalıştır").toBe(true);
  });
});
