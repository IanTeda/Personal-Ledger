# Handoff: Desktop New Ledger

`New Ledger.dc.html` (serve with `mise run mockups`; it reads `../support.js` and `../styles.css`) draws `:new` end to end: the file explorer's New mode, the Create ledger Dialog's two stages, the Dashboard the new Ledger opens on, and the refusals. DESKTOP-180 moved here from the Shell deck (`../01-shell/`, frame 1e·new); the rest are new. The TUI draws the same flow in `../../tui-mockups/09-new-ledger/`.

Drawn at the Large reference frame, 1280 × 800. The explorer is 640px (`navigation/explorer.rs`), the Dialog 420px (`dialog::WIDTH`).

## Cards

| ID | Step | Drawn as |
| --- | --- | --- |
| DESKTOP-180 | 1 · File | the explorer in New mode, titled **Create ledger**, `teda-2027` typed, **Next** live |
| DESKTOP-212 | 2 · Base unit | the Dialog prefilled from the Locale: AUD, Currency, Australian dollar, 2 |
| DESKTOP-213 | 3 · Ledger | Ledger name `teda-2027`, Owner, Financial year starts with its list open on July |
| DESKTOP-214 | Created | the Dashboard of the new Ledger, the setup order in place of the charts, the Toast **Created ledger teda-2027.pldb** |
| DESKTOP-215 | refusal | File name `teda` already in the folder, refused under the field, **Next** off |
| DESKTOP-216 | refusal | Ledger name blank, refused under the field and on the status line, **Create** off |

## The flow

`:new` is three steps shown as one strip, `1 · File`, `2 · Base unit`, `3 · Ledger`, under the title **Create ledger** on both surfaces. The current step is bold with a 2px accent underline; a step done is muted with a ✓. Every step is prefilled (the Data folder and a name the person types, the Locale's Currency, the file name and the Locale's financial year), so `enter` on each makes a working Ledger. Only step 3 writes, and only its button says **Create**; the status line names the step, `**Base unit** (2 of 3)`, beside its keys.

- **1 · File.** The explorer opens in the Data folder with the File name field focused; the line under it reads `Saved as <name>.pldb in <folder>.` `tab` moves focus to the listing and back. `enter` or **Next** hands the path to the Create ledger Dialog and writes nothing. `esc` or **Cancel** closes.
- **2 · Base unit.** Add unit's fields over the Locale's Currency, Price Source Manual entry. **Back** (or `esc`) returns to step 1 with the name kept; **Next** is live while the unit is valid.
- **3 · Ledger.** Ledger name, Owner (optional) and Financial year starts. `esc` closes an open list, then goes Back keeping everything typed. **Create** claims the file, migrates and writes in one transaction, and opens the Ledger.
- **Created.** The Ledger opens on the Dashboard with `Created ledger <name>.pldb`. With no Accounts the Dashboard shows the setup order from `docs/new-ledger-workflow.md`: one row per step with why it comes there and its Command. `j/k` moves, `enter` runs the row's Command; the first step not done is selected. A step ticks itself once the Ledger holds one (a Unit beside the base, an Institution beside Personal, an Account, a Category, a Transaction); the list goes for good once the first Transaction is in.

## What changes from today

The Desktop builds the Dialog as two stages (#1358) after an explorer that says **New ledger file** and **Create**. The deck proposes:

1. **One Create.** The explorer's New-mode title becomes **Create ledger** and its button **Next** (`desktop-explorer-new`, `desktop-explorer-new-button`), so the flow has one Create, the one that writes.
2. **Three steps, one strip.** The explorer draws the strip with `1 · File` current, and the Dialog's steps become `2 · Base unit` and `3 · Ledger` (`ledger-creation-step`, `ledger-creation-stage-count` with a total of 3).
3. **Back from Base unit.** Back and `esc` on the Base unit stage return to the explorer with the folder and name kept, where today they cancel.
4. **The file under the title.** The Dialog's header shows the file name on its right.
5. **The empty-Ledger Dashboard** (DESKTOP-214) is new: the Dashboard deck (`../02-dashboard/`) draws only the no-Ledger shell and a full Ledger.

## Seams to decide

- **Back across surfaces.** Back from Base unit reopens the explorer, a different Presenter (`lib-shell`'s `ExplorerPresenter`) from the Dialog's (`lib-ledger-creation`'s `CreateLedgerPresenter`). Either the Shell keeps the chosen path and reopens the explorer in New mode on it, or the explorer becomes the Dialog's first stage. The first keeps both Presenters as they are and needs a new outcome, `CreateLedgerOutcome::BackToFile(path)`.
- **Setup progress.** The setup list needs a read port over the Units, Institutions, Accounts, Categories and Transactions counts, answered like `StoredShellReads`' rail counts.
