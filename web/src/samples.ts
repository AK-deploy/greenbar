import film from "../../samples/film.tsv?raw";
import partner from "../../samples/partner.tsv?raw";
import tips from "../../samples/tips.tsv?raw";
import { readTsv, type Payout } from "./book.ts";
import { fromA1, type Pos } from "./cells.ts";

export interface Sample {
  id: string;
  name: string;
  cells: Map<Pos, string>;
  moneyIn: Pos;
  payouts: Payout[];
  /** Where the money slider starts, in dollars. */
  start: number;
  /** The formula shown first. */
  look: Pos;
  /** Numbers that may be retyped once the sheet is live. */
  retype: Pos[];
}

function sample(id: string, name: string, tsv: string, start: number, look: string, pays: Record<string, string>, retype: string[] = []): Sample {
  return {
    id,
    name,
    cells: readTsv(tsv),
    moneyIn: fromA1("B3"),
    payouts: Object.entries(pays).map(([cell, to]) => ({ cell: fromA1(cell), to })),
    start,
    look: fromA1(look),
    retype: retype.map((cell) => fromA1(cell)),
  };
}

export const samples: Sample[] = [
  sample("film", "Film", film, 1_900_000, "E9", {
    E6: "Collection agent", E7: "Sales agent", E8: "Bank", E9: "Investors", E10: "Crew",
    E13: "Investors", E14: "Director", E15: "Lead actor", E16: "Producer",
  }),
  sample("partner", "Partner", partner, 120_000, "B12", {
    B11: "Tax account", B12: "Partner", B13: "Referrer", B14: "Us",
  }),
  sample("tips", "Tips", tips, 640, "E6", { E6: "Maya", E7: "Tomas", E8: "Ines", E9: "Kofi" }, ["B6", "B7", "B8", "B9"]),
];
