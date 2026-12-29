# What the engine knows

**71 functions:** `SUM`, `MIN`, `MAX`, `AVERAGE`, `MEDIAN`, `PRODUCT`, `COUNT`, `COUNTA`, `LARGE`, `SMALL`, `SUMPRODUCT`, `SUMIF`, `COUNTIF`, `AVERAGEIF`, `SUMIFS`, `COUNTIFS`, `AVERAGEIFS`, `MINIFS`, `MAXIFS`, `RANK`, `IF`, `IFS`, `IFERROR`, `IFNA`, `SWITCH`, `ISBLANK`, `ISNUMBER`, `ISTEXT`, `ISERROR`, `ISNA`, `AND`, `OR`, `NOT`, `CHOOSE`, `ABS`, `SIGN`, `INT`, `ROUND`, `ROUNDUP`, `ROUNDDOWN`, `TRUNC`, `CEILING`, `FLOOR`, `MROUND`, `MOD`, `POWER`, `SQRT`, `EXP`, `LN`, `PMT`, `VLOOKUP`, `HLOOKUP`, `XLOOKUP`, `LOOKUP`, `MATCH`, `INDEX`, `ROW`, `COLUMN`, `ROWS`, `COLUMNS`, `DATE`, `YEAR`, `MONTH`, `DAY`, `DAYS`, `WEEKDAY`, `EDATE`, `EOMONTH`, `DATEDIF`, `TODAY`, `NOW`.

**Operators:** `+ - * / ^ %`, `= <> < <= > >=`, and brackets. They also work on whole ranges, as in `SUMPRODUCT((B3>A6:A8)*(B3-A6:A8)*C6:C8)`.

**Places:** `A1`, `$A$1`, `A1:B9`, `Tab!A1` and `'Tab name'!A1`. When a file is opened, a name that stands for one place is replaced by that place.

**Dates** are counted as Excel counts them, including the 29 February 1900 that never was. `TODAY()` and `NOW()` read the ledger's clock.

## Limits

- 1,000 filled cells, 1,024 characters in a cell, 4,096 cells in a range.
- A sheet whose cells go round in a circle is refused.

## Where it differs from Excel

- Numbers have 18 decimal places in place of Excel's 15 or so significant digits. `=0.1+0.2-0.3` is exactly 0.
- `DATEDIF` with its dates the wrong way round gives `#NUM!`, as Excel's documentation says. Some saved workbooks hold another number.
- `&`, `TEXT`, `LEFT` and other functions that build text are refused. So are table names, links to other workbooks, `INDIRECT` and `OFFSET`.

## The comparison with Excel

`web/scripts/excel-check.ts <folder>` takes every formula in a folder of workbooks last saved by Microsoft Excel, runs it alone on the values Excel saved in the cells it reads, and compares the result with the one Excel saved. Formulas that change with the clock or by chance are left out.

On the 912 tasks of SpreadsheetBench v0.1, that is 944,578 formulas in 4,550 files. Copies of one formula down a column count each time. Counted once per shape they are 17,195 formulas, of which the engine accepts 8,174 and gives Excel's answer for 8,125.

The full result, with the reasons formulas were refused, is in [excel-check.json](excel-check.json).
