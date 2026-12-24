# Several currencies

Not built yet. This describes what the ledger should do.

A file that says nothing about currencies behaves exactly as before, with every command. A
file that names its main currency can use others as well:

```
currency EUR
decimals JPY 0
rate 2026-01-01 USD 0.90
rate 2026-01-01 JPY 0.0055

2026-01-05 Taxi in Tokyo
  travel       3000 JPY
  cash        -3000 JPY

2026-01-08 Dollars from the bank
  cash          100 USD
  bank
```

## Reading

- `currency CODE` names the main currency. A code is three capital letters. The line stands
  before all entries and all other lines about currencies, and only once.
- `decimals CODE N` says how many digits a currency has after the point, 0 to 4; without it
  there are 2. These lines stand before the first entry. An amount may have fewer digits than
  its currency, but not more.
- `rate DATE CODE NUMBER` says that from this day on, one CODE is worth NUMBER in the main
  currency, until a later rate for CODE. NUMBER is above 0, with up to 6 digits after the
  point. Rates may stand anywhere outside of entries, in any order. A second rate for the same
  day and currency is a mistake, and so is a rate for the main currency.
- An amount may be followed by a space and a code. Without one it is in the main currency. In
  a file without a main currency, a code is a mistake.
- Mistakes are reported as before, with the number of the line.

## Value

- The value of an amount on a day is the amount times the rate of that day, in the main
  currency. To get to another currency than the main one, divide by its rate of that day.
- Calculate exactly and round once, at the end, to the digits of the wanted currency; half
  of the last digit rounds away from zero.
- If a rate is needed and there is none for that day yet, that is a mistake: `line N: …`
  with the line of the entry, or `no rate for CODE` if no single entry is to blame.

## Adding up to zero

- If all amounts of an entry are in one currency, they add up to zero in it. No rate is
  needed. An amount that was left out is in this currency.
- Otherwise the values of the amounts, on the day of the entry and each rounded, add up to
  zero in the main currency. An amount that was left out is in the main currency.

## Commands

In a file with a main currency, every amount that people read is followed by a space and
its code, also the main one. Amounts with different numbers of digits are aligned to the
right together with their code.

- `balance` prints one line for each account and currency, first by account, then by code.
  Sums of zero are left out as before.
- `register` keeps the sum so far for each currency on its own.
- `monthly` prints one line for each month, account and currency, in this order.
- `balance`, `register` and `monthly` take `--in CODE` and then show everything in that
  currency:
  - `balance` takes the sum of each account in each currency, its value on the day of
    `--until`, or of the latest entry without it, and adds these up.
  - `register` and `monthly` take the value of each amount on the day of its entry and add
    these up.
  - Without a main currency in the file, or for a currency that is neither the main one nor
    has a rate, that ends with exit code 1 and a message on the error output.
- `export` adds two columns after `amount`: `currency`, and `value`, the value in the main
  currency on the day of the entry. If there is no rate for it, `value` is empty in CSV and
  `null` in JSON. `amount` stays without a code.
- `format` begins with the `currency` line, then `decimals` by code, then `rate` by date and
  code, one line each, then an empty line and the entries. Comments are lost as before.
  Amounts in other currencies have their code, those in the main one do not. Within an entry
  the numbers are aligned to the right without the codes. Rates are written without zeros
  at the end (`0.9`, `2`).
- `check` also finds, after everything else and by code: `currency CODE has no rate` for a
  currency that is used but has none, and `rate for CODE is never used` for the opposite.
