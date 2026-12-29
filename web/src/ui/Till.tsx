/** The big number, the one button, and whether the deal holds. */
import type { Trouble } from "../deal.ts";
import { money, shortAddress, shortMoney } from "../format.ts";
import {
  addMoney, amount, askEveryone, book, built, busy, changed, deal, likeExcel, live, pay, payments, problem, publish, received,
  setAmount, undo, votes,
} from "../state.ts";
import { saveFile } from "../start.ts";
import { toA1 } from "../cells.ts";
import { Icon } from "./icons.tsx";

const EXPLORER = "https://stellar.expert/explorer/testnet";

export function Till() {
  const sheet = live.value;
  return (
    <section class="till">
      <p class="what">The spreadsheet that pays people</p>
      <label>
        <span>Money in</span>
        <input
          class="amount"
          inputMode="decimal"
          value={money(amount.value)}
          size={Math.max(6, money(amount.value).length)}
          onFocus={(e) => e.currentTarget.select()}
          onChange={(e) => {
            setAmount(Number(e.currentTarget.value.replace(/[^\d.]/g, "")));
            e.currentTarget.value = money(amount.value);
          }}
          onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
        />
      </label>
      <Main />
      {problem.value ? <p class="bad"><Icon name="cross" size={16} />{problem.value}</p> : <Verdict />}
      {likeExcel.value && <LikeExcel {...likeExcel.value} />}
      <p class="where">
        {sheet && (
          <>
            <a href={`${EXPLORER}/contract/${sheet.address}`} target="_blank" rel="noreferrer">
              <Icon name="link" size={16} />{shortAddress(sheet.address)}
            </a>
            <button class="quiet" aria-label="Copy link" onClick={() => navigator.clipboard.writeText(location.href)}>
              <Icon name="copy" size={16} />
            </button>
          </>
        )}
        {payments.value[0] && (
          <a href={`${EXPLORER}/tx/${payments.value[0].hash}`} target="_blank" rel="noreferrer">
            <Icon name="check" size={16} />{shortMoney(payments.value[0].amount)}
          </a>
        )}
        <button class="quiet" onClick={() => void saveFile()}><Icon name="save" size={16} />Excel</button>
      </p>
    </section>
  );
}

/** The one thing to do next. */
function Main() {
  if (busy.value) return <button class="main" disabled><Dots label={busy.value} /></button>;
  if (!live.value) {
    // A falling share is a warning; the other troubles would stop the sheet from paying.
    const stuck = deal.value?.troubles.some((t) => t.kind !== "falls");
    const ready = built.value?.ok && book.value.payouts.length > 0 && !stuck;
    return <button class="main" disabled={!ready} onClick={publish}>Make it pay</button>;
  }
  if (changed.value) {
    const { yes, all, mine } = votes.value!;
    return (
      <div class="ask">
        <button class="main" disabled={!mine || !built.value?.ok} onClick={askEveryone}>
          {yes ? "Agree" : `Ask all ${all}`}
        </button>
        {yes ? <span>{yes} of {all}</span> : <button class="quiet" onClick={undo}><Icon name="back" />Undo</button>}
      </div>
    );
  }
  const more = amount.value - received.value;
  if (more <= 0) return <button class="main again" onClick={addMoney}>Add money</button>;
  return <button class="main" onClick={pay}>Pay {money(more)}</button>;
}

function LikeExcel({ same, formulas, frozen }: { same: number; formulas: number; frozen: number }) {
  const all = formulas + frozen;
  return (
    <p class={same === all ? "good" : "bad"}>
      <Icon name={same === all ? "check" : "cross"} size={16} />{same} of {all} same as Excel
    </p>
  );
}

export function Dots({ label }: { label?: string | null }) {
  return <span class="busy">{label}<i /><i /><i /></span>;
}

function Verdict() {
  const b = built.value;
  if (b && !b.ok) return <p class="bad"><Icon name="cross" size={16} />{toA1(b.at)}: {b.why}</p>;
  if (!book.value.payouts.length) return <p class="bad"><Icon name="person" size={16} />Pick who gets paid</p>;
  const shape = deal.value;
  if (!shape) return null;
  const [worst] = shape.troubles;
  if (worst) {
    return (
      <button class="bad" onClick={() => setAmount(worst.at)}>
        <Icon name="cross" size={16} />{words(worst)}
      </button>
    );
  }
  return <p class="good"><Icon name="check" size={16} />{shape.tried.toLocaleString("en-US")} amounts tried</p>;
}

function words(t: Trouble): string {
  // Trials sit a cent either side of a deal's own numbers.
  const at = `past ${money(Math.floor(t.at))}`;
  switch (t.kind) {
    case "too-much": return `Pays ${money(t.by!)} too much ${at}`;
    case "falls": return `${t.who} loses ${money(t.by!)} ${at}`;
    case "fault": return `${t.who} breaks ${at}`;
  }
}
