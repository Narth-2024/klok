import fs from "node:fs";

const tag = process.argv[2] ?? process.env.GITHUB_REF_NAME ?? "";
const expected = tag.replace(/^v/, "");
if (!expected) {
  console.error("Uso: node scripts/verify-release-version.mjs vX.Y.Z (ou GITHUB_REF_NAME)");
  process.exit(1);
}

const readJson = (path) => JSON.parse(fs.readFileSync(path, "utf8"));
const packageVersion = readJson("apps/desktop/package.json").version;
const tauriVersion = readJson("apps/desktop/src-tauri/tauri.conf.json").version;
const cargoToml = fs.readFileSync("Cargo.toml", "utf8");
const workspaceVersion = cargoToml.match(/^\[workspace\.package\][\s\S]*?^version = "([^"]+)"/m)?.[1];

const mismatches = [];
if (packageVersion !== expected) mismatches.push(`apps/desktop/package.json=${packageVersion}`);
if (tauriVersion !== expected) mismatches.push(`tauri.conf.json=${tauriVersion}`);
if (workspaceVersion !== expected) mismatches.push(`Cargo.toml=${workspaceVersion}`);

if (mismatches.length > 0) {
  console.error(`Tag ${tag} não corresponde à versão do projeto (esperado ${expected}): ${mismatches.join(", ")}`);
  process.exit(1);
}
console.log(`Versão ${expected} confirmada em package.json, tauri.conf.json e Cargo.toml.`);
