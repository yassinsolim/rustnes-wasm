// Builds the emulator for the browser and puts it where Vite and the tests import it.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, statSync } from "node:fs";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../..", import.meta.url));
const args = ["build", "--release", "--quiet", "--locked", "-p", "rustnes-wasm", "--target", "wasm32-unknown-unknown"];
execFileSync("cargo", args, { cwd: root, stdio: "inherit" });
const out = `${root}/web/src/wasm`;
mkdirSync(out, { recursive: true });
copyFileSync(`${root}/target/wasm32-unknown-unknown/release/rustnes_wasm.wasm`, `${out}/rustnes.wasm`);
console.log(`rustnes.wasm: ${(statSync(`${out}/rustnes.wasm`).size / 1024).toFixed(0)} KiB`);
