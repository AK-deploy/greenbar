/** The Rust engine the contract runs, called from TypeScript. */
import type { Pos } from "./cells.ts";

export type Value =
  | { kind: "empty" }
  | { kind: "number"; n: bigint }
  | { kind: "logical"; b: boolean }
  | { kind: "text"; t: string }
  | { kind: "fault"; label: string };

export type Built = { ok: true; program: Uint8Array } | { ok: false; at: Pos; why: string };

/** Numbers carry 18 decimal places. */
export const ONE = 10n ** 18n;

const LOST = "=#N/A";
const FAULTS = ["#DIV/0!", "#VALUE!", "#REF!", "#NUM!", "#N/A"];

interface Exports {
  memory: WebAssembly.Memory;
  alloc(len: number): number;
  release(ptr: number, len: number): void;
  build(ptr: number, len: number): number;
  run(ptr: number, len: number): number;
  sweep(ptr: number, len: number): number;
  reads(ptr: number, len: number): number;
}

export class Engine {
  private readonly wasm: Exports;

  private constructor(wasm: Exports) {
    this.wasm = wasm;
  }

  static async load(bytes: BufferSource): Promise<Engine> {
    const { instance } = await WebAssembly.instantiate(bytes, {});
    return new Engine(instance.exports as unknown as Exports);
  }

  build(cells: Map<Pos, string>, tabs: string[]): Built {
    const out = new Writer();
    out.u16(tabs.length);
    for (const name of tabs) out.text(name);
    out.u16(cells.size);
    for (const [at, text] of cells) out.u32(at).text(text);
    const r = this.call("build", out);
    if (r.u8() === 1) return { ok: true, program: r.rest() };
    return { ok: false, at: r.u32(), why: new TextDecoder().decode(r.rest()) };
  }

  /** Builds what can be built: a cell that cannot be read counts as `#N/A`, and
   *  so does whatever needs it. */
  salvage(cells: Map<Pos, string>, tabs: string[]): Uint8Array | null {
    const left = new Map(cells);
    for (let tries = 0; tries < 50; tries++) {
      const result = this.build(left, tabs);
      if (result.ok) return result.program;
      if (left.get(result.at) === LOST) return null;
      left.set(result.at, LOST);
    }
    return null;
  }

  run(program: Uint8Array, inputs: Map<Pos, bigint>, now: number): Map<Pos, Value> {
    const r = this.call("run", new Writer().u64(now).inputs(inputs).bytes(program));
    const values = new Map<Pos, Value>();
    while (!r.done) values.set(r.u32(), r.value());
    return values;
  }

  /** The watched cells' values for each amount tried in one cell. */
  sweep(
    program: Uint8Array,
    inputs: Map<Pos, bigint>,
    now: number,
    vary: Pos,
    amounts: bigint[],
    watched: Pos[],
  ): Value[][] {
    const out = new Writer().u64(now).inputs(inputs).u32(vary).u32(amounts.length);
    for (const n of amounts) out.i128(n);
    out.u16(watched.length);
    for (const at of watched) out.u32(at);
    const r = this.call("sweep", out.bytes(program));
    return amounts.map(() => watched.map(() => r.value()));
  }

  /** The cells a formula reads directly. */
  reads(program: Uint8Array, at: Pos): Pos[] {
    const r = this.call("reads", new Writer().u32(at).bytes(program));
    const found: Pos[] = [];
    while (!r.done) found.push(r.u32());
    return found;
  }

  private call(name: "build" | "run" | "sweep" | "reads", input: Writer): Reader {
    const bytes = input.finish();
    const ptr = this.wasm.alloc(bytes.length);
    new Uint8Array(this.wasm.memory.buffer, ptr, bytes.length).set(bytes);
    const out = this.wasm[name](ptr, bytes.length);
    this.wasm.release(ptr, bytes.length);
    const length = new DataView(this.wasm.memory.buffer).getUint32(out, true);
    const copy = new Uint8Array(this.wasm.memory.buffer, out + 4, length).slice();
    this.wasm.release(out, length + 4);
    return new Reader(copy);
  }
}

class Writer {
  private buf = new Uint8Array(1024);
  private view = new DataView(this.buf.buffer);
  private len = 0;

  private room(n: number): number {
    const at = this.len;
    this.len += n;
    if (this.len > this.buf.length) {
      const bigger = new Uint8Array(Math.max(this.len, this.buf.length * 2));
      bigger.set(this.buf);
      this.buf = bigger;
      this.view = new DataView(bigger.buffer);
    }
    return at;
  }

  u16(n: number): this {
    const at = this.room(2);
    this.view.setUint16(at, n);
    return this;
  }

  u32(n: number): this {
    const at = this.room(4);
    this.view.setUint32(at, n);
    return this;
  }

  u64(n: number): this {
    const at = this.room(8);
    this.view.setBigUint64(at, BigInt(Math.floor(n)));
    return this;
  }

  i128(n: bigint): this {
    const at = this.room(16);
    this.view.setBigInt64(at, n >> 64n);
    this.view.setBigUint64(at + 8, BigInt.asUintN(64, n));
    return this;
  }

  bytes(b: Uint8Array): this {
    const at = this.room(b.length);
    this.buf.set(b, at);
    return this;
  }

  text(t: string): this {
    const b = new TextEncoder().encode(t);
    return this.u16(b.length).bytes(b);
  }

  inputs(inputs: Map<Pos, bigint>): this {
    this.u16(inputs.size);
    for (const [at, n] of inputs) this.u32(at).i128(n);
    return this;
  }

  finish(): Uint8Array {
    return this.buf.subarray(0, this.len);
  }
}

class Reader {
  private at = 0;
  private readonly buf: Uint8Array;
  private readonly view: DataView;

  constructor(buf: Uint8Array) {
    this.buf = buf;
    this.view = new DataView(buf.buffer, buf.byteOffset, buf.length);
  }

  get done(): boolean {
    return this.at >= this.buf.length;
  }

  u8(): number {
    return this.buf[this.at++];
  }

  u32(): number {
    this.at += 4;
    return this.view.getUint32(this.at - 4);
  }

  rest(): Uint8Array {
    const rest = this.buf.slice(this.at);
    this.at = this.buf.length;
    return rest;
  }

  value(): Value {
    switch (this.u8()) {
      case 1:
        this.at += 16;
        return {
          kind: "number",
          n: (this.view.getBigInt64(this.at - 16) << 64n) | this.view.getBigUint64(this.at - 8),
        };
      case 2:
        return { kind: "logical", b: this.u8() === 1 };
      case 3: {
        const length = this.view.getUint16(this.at);
        this.at += 2 + length;
        return { kind: "text", t: new TextDecoder().decode(this.buf.subarray(this.at - length, this.at)) };
      }
      case 4:
        return { kind: "fault", label: FAULTS[this.u8()] };
      default:
        return { kind: "empty" };
    }
  }
}

/** An 18-place number as someone would type it. */
export function plain(n: bigint): string {
  const digits = (n < 0n ? -n : n).toString().padStart(19, "0");
  const text = `${digits.slice(0, -18)}.${digits.slice(-18)}`.replace(/\.?0+$/, "");
  return n < 0n ? `-${text}` : text;
}
