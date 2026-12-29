/** What has just happened: who was paid how much, or who agreed. */
import { EXPLORER, money, shortMoney } from "../format.ts";
import { agreed, book, payments, people } from "../state.ts";
import { Icon } from "./icons.tsx";

export function News() {
  if (agreed.value) {
    return (
      <ul class="news" aria-label="Agreed">
        <li class="what-for"><Icon name="check" size={16} />All {agreed.value.length} agreed</li>
        {agreed.value.map((name) => <li key={name}>{name}</li>)}
      </ul>
    );
  }
  const [last] = payments.value;
  if (!last || last.book !== book.value) return null;
  return (
    <ul class="news" aria-label="Paid" key={last.hash}>
      <li class="what-for">
        <a href={`${EXPLORER}/tx/${last.hash}`} target="_blank" rel="noreferrer">
          <Icon name="check" size={16} />{shortMoney(last.amount)} paid
        </a>
      </li>
      {people.value.filter((name) => last.sent.get(name)).map((name) => (
        <li key={name}>{name} <b>{money(last.sent.get(name)!)}</b></li>
      ))}
    </ul>
  );
}
