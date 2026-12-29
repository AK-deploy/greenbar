/** The deal as green bars: each person is a stripe, as wide as their share. */
import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { toDollars, type Deal } from "../deal.ts";
import { money, shortMoney } from "../format.ts";
import { amount, book, busy, deal, focusPerson, live, received, selected, setAmount, values } from "../state.ts";

interface Band {
  name: string;
  path: string;
  /** Where the name starts: at the left of the widest part. */
  label: { x: number; y: number; height: number } | null;
}

/** Width of a letter against its height. */
const LETTER = 0.62;
/** Size of a sum against the name before it. */
const SUM = 0.62;

export function Stripes() {
  const box = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ width: 900, height: 320 });
  useEffect(() => {
    const watch = new ResizeObserver(([entry]) => {
      const { width, height } = entry.contentRect;
      setSize({ width, height });
    });
    watch.observe(box.current!);
    return () => watch.disconnect();
  }, []);

  const shape = deal.value;
  const { width, height } = size;
  const bands = useMemo(() => (shape ? layOut(shape, width, height) : []), [shape, width, height]);
  const top = shape?.amounts.at(-1) ?? 1;
  const x = (n: number) => (n / top) * width;
  const here = x(amount.value);

  const share = (name: string) =>
    book.value.payouts
      .filter((p) => p.to === name)
      .reduce((sum, { cell }) => {
        const value = values.value.get(cell);
        return value?.kind === "number" ? sum + toDollars(value.n) : sum;
      }, 0);

  const pull = (e: PointerEvent) => {
    if (busy.value || !(e.buttons & 1)) return;
    const { left } = box.current!.getBoundingClientRect();
    const raw = ((e.clientX - left) / width) * top;
    const step = 10 ** Math.max(0, Math.floor(Math.log10(top)) - 2);
    setAmount(Math.min(top, Math.max(0, Math.round(raw / step) * step)));
  };

  return (
    <div class="stripes" ref={box}>
      <svg
        width={width}
        height={height}
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId);
          pull(e);
        }}
        onPointerMove={pull}
        role="img"
        aria-label="Who gets what share as money comes in"
      >
        <defs>
          <clipPath id="in"><rect width={Math.max(0, here)} height={height} /></clipPath>
          <pattern id="unshared" width="8" height="8" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
            <rect width="8" height="8" class="unshared-back" /><rect width="2" height="8" class="unshared-line" />
          </pattern>
        </defs>
        <rect width={width} height={height} fill="url(#unshared)" />
        {["later", "now"].map((when) => (
          <g key={when} class={when} clip-path={when === "now" ? "url(#in)" : undefined}>
            {when === "now" && <rect width={width} height={height} fill="url(#unshared)" />}
            {bands.map((band, i) => (
              <path
                key={band.name}
                d={band.path}
                class={`band ${i % 2 ? "even" : "odd"} ${dim(band.name)}`}
                onPointerEnter={() => (focusPerson.value = band.name)}
                onPointerLeave={() => (focusPerson.value = null)}
                onClick={() => (selected.value = book.value.payouts.find((p) => p.to === band.name)!.cell)}
              />
            ))}
            {bands.map((band, i) => band.label && (
              <text
                key={band.name}
                x={band.label.x}
                y={band.label.y}
                font-size={band.label.height}
                class={`name ${i % 2 ? "even" : "odd"} ${dim(band.name)}`}
              >
                {band.name}
                <tspan dx={band.label.height * 0.35} font-size={band.label.height * SUM}>{money(share(band.name))}</tspan>
              </text>
            ))}
          </g>
        ))}
        {shape?.troubles.map((t) => (
          <line key={t.kind + t.who} x1={x(t.at)} x2={x(t.at)} y1={0} y2={height} class="trouble-line" />
        ))}
        {live.value && received.value > 0 && received.value < amount.value && (
          <line x1={x(received.value)} x2={x(received.value)} y1={0} y2={height} class="received" />
        )}
      </svg>
      <div class="handle" style={{ transform: `translateX(${here}px)` }}>
        <output class={here > width - 90 ? "left" : here < 90 ? "right" : ""}>{money(amount.value)}</output>
      </div>
      <input
        type="range"
        class="keys"
        aria-label="Money in"
        min={received.value}
        max={top}
        step={top / 200}
        value={amount.value}
        onInput={(e) => setAmount(Number(e.currentTarget.value))}
      />
      <div class="scale" aria-hidden="true">
        <span>$0</span><span>{shortMoney(top / 2)}</span><span>{shortMoney(top)}</span>
      </div>
    </div>
  );
}

function dim(name: string): string {
  return focusPerson.value && focusPerson.value !== name ? "dim" : "";
}

function layOut(deal: Deal, width: number, height: number): Band[] {
  const { amounts, people, shares } = deal;
  const last = amounts.length - 1;
  // At nothing in, show how the first dollar goes.
  const at = (i: number) => Math.max(1, i);
  const whole = amounts.map((_, i) => Math.max(amounts[at(i)], shares.reduce((sum, s) => sum + Math.max(0, s[at(i)]), 0)));
  const floor = amounts.map(() => 0);
  return people.map((name, p) => {
    const upper = [...floor];
    amounts.forEach((_, i) => (floor[i] += Math.max(0, shares[p][at(i)]) / whole[i]));
    const px = (i: number) => (i / last) * width;
    const line = (edge: number[], order: number[]) => order.map((i) => `${px(i).toFixed(1)},${(edge[i] * height).toFixed(1)}`).join("L");
    const forward = amounts.map((_, i) => i);
    const path = `M${line(upper, forward)}L${line([...floor], [...forward].reverse())}Z`;
    return { name, path, label: placeName(name, money(shares[p][last]), upper, floor, width, height) };
  });
}

/** Finds the biggest size at which a name and its largest sum fit inside the stripe. */
function placeName(name: string, sum: string, upper: number[], lower: number[], width: number, height: number): Band["label"] {
  const last = upper.length - 1;
  for (let size = 30; size >= 11; size -= 1) {
    const letters = name.length + (sum.length + 1) * SUM;
    const span = Math.ceil(((letters * size * LETTER + 24) / width) * last);
    let best: { x: number; y: number; room: number } | null = null;
    for (let i = 0; i + span <= last; i += 2) {
      const [top, bottom] = [Math.max(...upper.slice(i, i + span + 1)), Math.min(...lower.slice(i, i + span + 1))];
      const room = (bottom - top) * height;
      if (room > size * 1.25 && (!best || room > best.room + 1)) {
        best = { x: (i / last) * width + 12, y: ((top + bottom) / 2) * height, room };
      }
    }
    if (best) return { x: best.x, y: best.y, height: size };
  }
  return null;
}
