/** Cell addresses, packed as the contract packs them: sheet, row, column. */
export type Pos = number;

export function pos(tab: number, row: number, col: number): Pos {
  return ((tab << 26) | (row << 10) | col) >>> 0;
}

export function split(at: Pos): { tab: number; row: number; col: number } {
  return { tab: at >>> 26, row: (at >>> 10) & 0xffff, col: at & 0x3ff };
}

export function colName(col: number): string {
  const last = String.fromCharCode(65 + (col % 26));
  return col < 26 ? last : colName(Math.floor(col / 26) - 1) + last;
}

export function toA1(at: Pos): string {
  const { row, col } = split(at);
  return colName(col) + (row + 1);
}

export function fromA1(name: string, tab = 0): Pos {
  const m = /^([A-Z]{1,2})([1-9]\d*)$/i.exec(name);
  if (!m) throw new Error(`${name} is not a cell`);
  const col = [...m[1].toUpperCase()].reduce((n, c) => n * 26 + c.charCodeAt(0) - 64, 0) - 1;
  return pos(tab, Number(m[2]) - 1, col);
}
