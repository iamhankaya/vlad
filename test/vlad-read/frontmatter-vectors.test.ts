import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import * as yaml from "yaml";
import { fastFrontmatter } from "../../src/kb/frontmatter-fast.js";
import { Ajv } from "ajv";
import addFormatsModule from "ajv-formats";
// @ts-expect-error — düz .mjs üretici (tip bildirimi yok)
import { buildVectors, renderVectors, VECTORS_FILE } from "./gen-frontmatter-vectors.mjs";
// @ts-expect-error — düz .mjs üretici (tip bildirimi yok)
import { buildSchemaVectors, renderSchemaVectors, SCHEMA_VECTORS_FILE } from "./gen-schema-vectors.mjs";

const addFormats = ((addFormatsModule as any).default ?? addFormatsModule) as (a: Ajv) => Ajv;

// T20261128-22: Rust frontmatter testi (native/vlad-read/src/frontmatter.rs) bu dosyayı okur; TS hızlı yolu ya da yaml
// sürümü değişince dosya bayatlar ve bu test kırılır → `npm run build && node test/vlad-read/gen-frontmatter-vectors.mjs`.
describe("vlad-read frontmatter vektörleri", () => {
  it("dosya güncel (TS hızlı yol + yaml ile yeniden üretilince aynı)", () => {
    const want = renderVectors(buildVectors(fastFrontmatter, yaml));
    expect(readFileSync(VECTORS_FILE, "utf8") === want, "vektör dosyası bayat: üreticiyi çalıştır").toBe(true);
  });

  it("şema vektörleri güncel (schemas/*.schema.json + ajv ile yeniden üretilince aynı)", () => {
    const want = renderSchemaVectors(buildSchemaVectors(Ajv, addFormats));
    expect(readFileSync(SCHEMA_VECTORS_FILE, "utf8") === want, "şema vektörleri bayat: gen-schema-vectors.mjs").toBe(true);
  });
});
