// Loot Scout's rules, the same ones the PC app runs, compiled from ../core.
import code from "./core.wasm";

const write = new TextEncoder();
const read = new TextDecoder();
let core = null;

/** Puts a question to the rules. Throws if they can't make sense of it. */
export function ask(question) {
  const { room, ask, done, memory } = (core ??= new WebAssembly.Instance(code)).exports;
  let answer;
  try {
    const q = write.encode(JSON.stringify(question));
    const at = room(q.length);
    new Uint8Array(memory.buffer, at, q.length).set(q);
    const out = ask(at, q.length);
    const size = new DataView(memory.buffer).getUint32(out, true);
    answer = JSON.parse(read.decode(new Uint8Array(memory.buffer, out + 4, size)));
    done(out);
  } catch (e) {
    core = null; // it stopped halfway, so start afresh next time
    throw e;
  }
  // Store pages are big and their memory never shrinks back.
  if (memory.buffer.byteLength > 16 << 20) core = null;
  if (answer.error) throw new Error(answer.error);
  return answer;
}
