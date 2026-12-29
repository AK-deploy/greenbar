# Greenbar: the spreadsheet that pays people

Drop in the spreadsheet your deal is already written in. It becomes a Stellar contract that works out its own formulas and pays each person what their cell says, every time money arrives.

![A film's deal: the bars show who has what share of the money as it comes in, and the sheet below holds the formulas](docs/page.png)

**Watch it:** https://vimeo.com/1258632079 (65 seconds)

**Try it:** https://greenbar-pays.pages.dev (no wallet or sign-up, about a minute)

1. Pull the bar, or type an amount.
2. Press **Publish on Stellar**. The sheet goes on Stellar testnet as its own contract.
3. Press **Pay**. Play dollars reach the contract and leave for each person in the same transaction. Pull further and pay again to see the deal bend.

Or open [a sheet that is already live](https://greenbar-pays.pages.dev/#CBTEBULZC4EYC45XXQXAY6AA4DTD4DR3G5FBGLCJRB45V2YHK6ZE3572), or press **Yours** and pick an `.xlsx`.

## Who it is for

People who already split money with a spreadsheet: a small film's producer paying back a bank, investors and crew in order; a shop paying a partner on rising tiers; a bar sharing Friday's tips. Today someone reads the sheet and sends each transfer by hand, and the others trust that the sheet was followed. With Greenbar the sheet is what pays.

- Nobody holds the money or has a master key. The formulas change only when everyone the sheet pays says yes.
- A number that has to change, such as hours worked, can be left open to one named person.
- Before anything goes live the page tries the deal on thousands of amounts, from $0 to $10 billion, and closes in on every bend to the cent. It says so if the sheet would ever pay out more than came in, or if somebody loses money when more arrives.
- **Excel** hands the sheet back as a file with its formulas intact.

## Run it

Needs Node 22.12 or newer. No keys and no `.env`.

```
git clone https://github.com/AK-deploy/greenbar && cd greenbar
npm start
```

That opens the page at http://localhost:5173, working against testnet. The two compiled contracts and the engine are in the repository, so Rust is only needed to change them.

| To | Run | Needs |
|---|---|---|
| Test everything | `npm test` | Rust |
| Rebuild the contracts and the engine | `./tools/build.sh` | Rust with the two wasm targets, `stellar` 30.1 |
| Put your own copy on testnet | `cd web && node scripts/testnet.ts --new-keys` | Node 22.18 |

## On testnet

| What | Where |
|---|---|
| A film's sheet, live | [`CBTE…3572`](https://stellar.expert/explorer/testnet/contract/CBTEBULZC4EYC45XXQXAY6AA4DTD4DR3G5FBGLCJRB45V2YHK6ZE3572) |
| $250,000 paid in and shared out by the sheet | [`12d928d4…`](https://stellar.expert/explorer/testnet/tx/12d928d4a66234fb67656a932f8e5eae6e40cc8c9a05496182abbdf11ed050be) |
| $1,000,000 split between 70 people, in three transactions | [`eb189a6d…`](https://stellar.expert/explorer/testnet/tx/eb189a6d20aee7c8b21da636a3eb7c990d491ea2c94609a48a813a4d6f97bc74), [`27f8c5b3…`](https://stellar.expert/explorer/testnet/tx/27f8c5b303bc755b7b7ab5e66536fa425db75b781b0bb2466337d48d34e030dd), [`32af55e3…`](https://stellar.expert/explorer/testnet/tx/32af55e303171cefb17a2d413bfa0626badb029a046b84dd34ed77e26fbaadd7) |
| Play dollars, free for anyone | [`CC4Q…A24I`](https://stellar.expert/explorer/testnet/contract/CC4QKD77BPS6QI5IRMGUZWYRAVADKAZCOG5NDCXXE3ZPFOPGTONVA24I) |
| The sheet contract's code | `14afe532d76a75b12a952550f8458a32351e11af660c259ca8864c14fa9d224b` |

By hand, that $250,000 gives the collection agent 1% ($2,500), then the sales agent 15% of what is left ($37,125), and the bank, which is owed $432,000, takes the remaining $210,375. The transaction holds the same three transfers.

## How it works

`engine/` is a spreadsheet engine in Rust without the standard library or floating point: numbers are whole, with 18 decimal places. It turns the text of a sheet into a small program once, when the sheet is published, and runs that program each time money comes in. **The same code runs in the contract and, as WebAssembly, in the page**, so the page shows what the contract will do.

`contracts/sheet/` holds the sheet's text. When it is paid it puts the total ever received into the money cell, works out the sheet, and sends each person the difference between their cell and what they have had. One blocked account does not hold up the others.

`web/` is the page. It reads a live sheet straight from the network, and there is no server.

Putting the film's sheet on testnet, with 47 filled cells and 8 people, cost 1.38 XLM, which includes 120 days of rent. The $250,000 payment cost 0.08 XLM and used 5.7 million of the 400 million instructions a transaction may use. One payment reaches up to 30 people; for a longer list anyone can call `settle` again, and it carries on down the sheet.

## What was measured

| What | Result |
|---|---|
| Formulas from 4,550 workbooks last saved by Excel, compared with the answer Excel saved | 249,404 of the 250,135 the engine accepts are the same (99.7%); 7 are a different number |
| The same workbooks, formulas the engine accepts | 250,135 of 944,578 |

The [comparison](docs/excel-check.json) uses the workbooks of [SpreadsheetBench](https://github.com/RUCKBReasoning/SpreadsheetBench) (30 December 2026, `web/scripts/excel-check.ts`). Most refusals are links to other workbooks, table names and text functions. [What the engine knows](docs/formulas.md) has the full list.

## What it cannot do

- It runs on testnet with play dollars, and nobody outside has audited it. Do not point real money at it.
- A person with no address gets a test account whose key stays in your browser, which is how one visitor can say yes for everyone.
- A sheet can hold 1,000 filled cells. Formulas that build text, such as `A1&"x"`, and names of tables are refused. When you open a file, a formula the engine does not know is kept as Excel's last answer and counted on the page.
- If a share falls after it was paid, nobody pays back. The sheet pays in its own order until later money makes up the gap.

MIT licence. Built for Stellar Hacks: Full Orbit, December 2026.
