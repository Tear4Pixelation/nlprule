// Checks the lines of a file with the WebAssembly build, and prints the results like `check_server`.
// Usage: node check.mjs <nlprule_ffi.wasm> <tokenizer.bin> <rules.bin> <language> <sentences.txt>
import { readFileSync } from "node:fs";

const [wasmPath, tokenizerPath, rulesPath, language, sentencesPath] = process.argv.slice(2);
const wasm = readFileSync(wasmPath);
const { instance } = await WebAssembly.instantiate(wasm, {});
const library = instance.exports;

function pass(bytes) {
  const pointer = library.nlprule_allocate(bytes.length);
  new Uint8Array(library.memory.buffer, pointer, bytes.length).set(bytes);
  return [pointer, bytes.length];
}

function take(buffer) {
  const [pointer, length] = new Uint32Array(library.memory.buffer, buffer, 2);
  const bytes = new Uint8Array(library.memory.buffer, pointer, length).slice();
  library.nlprule_buffer_free(buffer);
  return bytes;
}

function load(tokenizer, rules) {
  const parts = [tokenizer, rules, new TextEncoder().encode(language)].map(pass);
  const checker = library.nlprule_load(...parts.flat());
  parts.forEach((part) => library.nlprule_free(...part));
  if (checker === 0) throw new Error("the files are not valid");
  return checker;
}

const seconds = (start) => ((performance.now() - start) / 1000).toFixed(2);
const memory = () => (library.memory.buffer.byteLength / 1048576).toFixed(0) + " MB";
library.nlprule_set_today(2014, 1, 1);

let start = performance.now();
let checker = load(readFileSync(tokenizerPath), readFileSync(rulesPath));
console.error(`load: ${seconds(start)} s, ${memory()}`);
const unpacked = [0, 1].map((part) => take(library.nlprule_unpacked(checker, part)));
library.nlprule_unload(checker);
start = performance.now();
checker = load(...unpacked);
console.error(`load unpacked: ${seconds(start)} s, ${unpacked[0].length + unpacked[1].length} bytes`);

const sentences = readFileSync(sentencesPath, "utf8").split("\n").filter((line) => line);
for (const round of ["first", "second"]) {
  start = performance.now();
  for (const sentence of sentences) {
    const text = pass(new TextEncoder().encode(sentence));
    const found = JSON.parse(new TextDecoder().decode(take(library.nlprule_check(checker, ...text))));
    library.nlprule_free(...text);
    if (round === "first") {
      const hits = found.map((hit) => `${hit.rule.split("/")[1] ?? hit.rule} ${sentence.slice(hit.start, hit.end)} -> ${hit.replacements[0] ?? ""}`);
      console.log(JSON.stringify(hits));
    }
  }
  console.error(`${sentences.length} sentences, ${round} time: ${seconds(start)} s, ${memory()}`);
}
