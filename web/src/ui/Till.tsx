/** The big number, the one button, and whether the deal holds. */
import type { Trouble } from "../deal.ts";
import { money, shortAddress, shortMoney } from "../format.ts";
import { amount, book, built, busy, deal, live, payments, problem, publish, pay, received, setAmount } from "../state.ts";
import { toA1 } from "../cells.ts";
import { Icon } from "./icons.tsx";

const EXPLORER = "https://stellar.expert/explorer/testnet";

export function Till() {
  const more = amount.value - received.value;
  const sheet = live.value;
  // A falling share is a warning; the other two would stop the sheet from paying.
  const stuck = deal.value?.troubles.some((t) => t.kind !== "falls");
  const ready = built.value?.ok && book.value.payouts.length > 0 && !stuck;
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
      {sheet ? (
        <button class="main" disabled={!!busy.value || more <= 0} onClick={pay}>
          {busy.value ? <Busy /> : more > 0 ? `Pay ${money(more)}` : "Paid"}
        </button>
      ) : (
        <button class="main" disabled={!!busy.value || !ready} onClick={publish}>
          {busy.value ? <Busy /> : "Make it pay"}
        </button>
      )}
      {problem.value ? <p class="bad"><Icon name="cross" size={16} />{problem.value}</p> : <Verdict />}
      {sheet && (
        <p class="where">
          <a href={`${EXPLORER}/contract/${sheet.address}`} target="_blank" rel="noreferrer">
            <Icon name="link" size={16} />{shortAddress(sheet.address)}
          </a>
          <button class="quiet" aria-label="Copy link" onClick={() => navigator.clipboard.writeText(location.href)}>
            <Icon name="copy" size={16} />
          </button>
          {payments.value[0] && (
            <a href={`${EXPLORER}/tx/${payments.value[0].hash}`} target="_blank" rel="noreferrer">
              <Icon name="check" size={16} />{shortMoney(payments.value[0].amount)}
            </a>
          )}
        </p>
      )}
    </section>
  );
}

function Busy() {
  return <span class="busy">{busy.value}<i /><i /><i /></span>;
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
