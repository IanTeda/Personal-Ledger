# Getting around

Personal Ledger is built so you can do nearly everything without touching the mouse. This page shows you the few keys worth learning. There are only a handful, and they work the same way in the terminal app and the desktop app, so if you use both, you won't have to relearn anything.

## The big idea

Every single thing you can do in Personal Ledger has a name, and you can always reach it by typing that name. Keyboard shortcuts are just faster ways to get there. So if you forget a shortcut, you're never stuck: open the command box (below), type what you want, and go.

## Three kinds of keys

Almost everything you'll do comes down to three ideas.

### 1. Jump somewhere with `g`

Press `g`, let go, then press a letter to leap straight to a screen. Think of it as "**g**o to…". So `g` then `a` takes you to Accounts, and `g` then `d` takes you to the Dashboard.

If you press `g` and then a letter that doesn't go anywhere, nothing happens and you're back where you started, so it's safe to poke around. In the desktop app, the `g` also gives up on its own if you wait about a second.

Here are the jump letters for each app:

| Go to | Terminal app | Desktop app |
| --- | --- | --- |
| Accounts | `g` `a` | `g` `a` shows where the Accounts screen will be; manage them in Settings › Accounts (`:settings accounts`) |
| Balance checks | `g` `k` shows where the Balance checks screen will be | `g` `k` shows where the Balance checks screen will be |
| Bills | `g` `w` says it isn't built yet | `g` `w` |
| Budgets | `g` `b` shows where the Budgets screen will be | `g` `b` |
| Categories | `g` `c` | `g` `c` shows where the Categories screen will be; manage them in Settings › Categories (`:settings categories`) |
| Dashboard | `g` `d` | `g` `d` |
| Documents | `g` `f` says it isn't built yet | `g` `f` |
| Payees | `:payees` | Settings › Payees (`:settings payees`) |
| Reports | `:reports` | `:reports` |
| Settings | `g` `s` | `g` `s` |
| Tags | `:tags` | Settings › Tags (`:settings tags`) |
| Transactions | `g` `t` shows where the Transactions screen will be | `g` `t` |
| Units | Settings › Units (`:settings units`) | Settings › Units (`:settings units`) |
| Notifications, Cash, Inventory, Loans, Credit cards, Investments | no key until it is built | no key until it is built |

In the desktop app, Accounts, Categories, Payees and Tags are managed on pages inside Settings. Their own screens aren't built yet: `g` `a`, `g` `c`, `:accounts`, `:categories`, `:tags` and `:payees` show where each will be, a page saying it isn't built yet, and they aren't on the sidebar until they are. `:settings` followed by a page name (such as `:settings tags`) opens any Settings page directly, and so does the Command alias `:<domain> settings` (`:tags settings`, `:units settings`). The other screens marked "not yet built" show the same page when you choose them.

Both apps read the same jump letters, and `g` `g` moves to the first row in both. The two apps don't share every screen yet, so a letter for a screen one app hasn't built shows where it will be.

### 2. Do anything by name with `:`

Press `:` (a colon) and a command box opens. Start typing what you want to do, like `accounts new`, and it suggests matches as you go. Press `Enter` to run it.

This is your safety net. If you can't remember a shortcut, or you're not sure where something lives, `:` will find it.

Every Command is listed in [Commands](commands.md), with its key in each app.

At the bottom of the box, just above the keys you can press, a line gives the selected Command's description in full, even when the list has cut it short.

In the desktop app the box takes the mouse too: a click selects a row and you can keep typing, a double-click runs it as `Enter` does, hovering a row shows its description on that line without moving the selection, and the mouse wheel moves the selection a row at a time.

A Command that can't run right now is still listed, drawn muted: it is **Unavailable**. Move onto it and the status line says why: `unavailable — No Ledger open` for one that needs an Open Ledger, where `Enter` does nothing, or `unavailable — not yet built` for one that app hasn't built yet.

Running a Command not yet built, by its key or by `Enter` on its row, shows you where it will be instead. One for a screen that isn't built yet shows that screen's "not yet built" page. One for an action on a screen that is built opens a small "not yet built" box over the screen you're on, titled with the Command; `Enter` or `Esc` closes it. Nothing is changed either way.

### 3. Search a screen

Some screens can be searched or filtered. In the terminal app, press `/` on the Accounts, Payees and Tags screens. In the desktop app, the search box on the Transactions screen narrows its rows. There is no search across every screen.

## Always know where you are

Personal Ledger is *modal*, which is a fancy way of saying the same key can mean different things depending on what you're doing. That sounds scarier than it is, because the status line at the bottom always tells you what's going on. There are four situations:

- **Normal:** the resting state, where keys are shortcuts. You won't see a label for this one.
- **Insert:** you're typing into a form, so your keys become text.
- **Command:** the `:` box is open.
- **Search:** you're typing a search or filter.

Ever unsure what a key will do? Glance at the bottom of the screen first.

## A few keys worth remembering

| Key | What it does |
| --- | --- |
| `?` | Shows help for the screen you're on |
| `Esc` | Goes back, or closes whatever's open |
| `:` | Opens the command box |
| `g` then a letter | Jumps to a screen |
| `u` | Undoes the last change (desktop app) |
| `ctrl`+`r` | Redoes what you undid (desktop app) |
| `ctrl`+`w` | Quits |

Each screen also has its own keys for things like adding, editing or deleting an item, and the help screen (`?`) lists them for wherever you are.

## Undo and redo

In the desktop app, every change you make is kept in **History**: Settings › General and Display, and every change to the Ledger, a delete and what it takes with it included. The one exception is Balance Checks, which can't be undone. Press `u` to undo the newest change and `ctrl`+`r` to redo what you undid; the status line says what was undone or redone, or that there is nothing to undo or redo. A dialog, the command box, a text field or the Transactions filter takes the key first, so there `u` types.

The header's **Undo** button opens the History list: the last six changes below a NOW line with how long ago each was made, and any you undid above it, faint. Click a row to undo or redo through it, several changes at once; an empty History shows "Nothing to undo". A new change after an undo discards what could be redone.

History lives in memory: it keeps the last 50 changes, is lost when you quit, and a Ledger's changes go when that Ledger closes. The terminal app has no History yet.

## Toasts

When something finishes, such as deleting an account or opening a ledger, a small message called a Toast pops up in the bottom-right corner, just above the status line. A coloured mark at its start tells you what kind it is:

| Mark | Kind | Stays for |
| --- | --- | --- |
| `i` | Info | 4 seconds |
| `✓` | Success | 4 seconds |
| `!` | Warning | 8 seconds |
| `✗` | Error | until you dismiss it |

Up to three Toasts show at once, newest at the bottom. If the same message comes up again, it shows a count such as `×2` instead of stacking a copy. A Toast waits while you have the command box, a dialog or help open, and in the desktop app while your mouse is over it. Long messages are cut short with `…`; the history shows them in full.

To get rid of a Toast in the desktop app, click the `✕` on it.

`Esc` deliberately leaves Toasts alone, so backing out of a dialog never loses an Error.

Missed one? Run **`:toasts`** to see every Toast from this session, newest first, with the time it came up. Press `Esc` to close it. The list holds the last 100 and is emptied when you quit.

If you'd rather not see Toasts, you can turn them off in [Settings](settings.md#toasts).

## Starting up

When the desktop app starts, it opens the Ledger that **On start** names in [Settings](settings.md#general-page), by default the one you had open when you last quit. A file named with `--file` or `file` always wins. With no Ledger to open, it starts with none open. It never creates a Ledger file on its own: only `:new` does that.

If the file it was told to open is missing, empty, a folder or won't open, an error Toast says which file and why. The app then starts with no Ledger open, and tries that file again next time.

With no Ledger open the app sits on the Dashboard, which offers `:open` and `:new`, and the status line says "No ledger open…". The rail shows the screens that need a Ledger dimmed and without their counts. Choosing one says "No Ledger open: :open or :new first" and leaves you where you are. This applies to a click, a `g` jump or a command. `:open`, `:new`, `?` for help and Settings still work. In Settings only the This device pages open: General, Display, Logs and About.

## Choosing the Data folder

In the desktop app, `:open` and `:new` start browsing in the **Data folder**, where Personal Ledger looks for Ledger files and keeps Documents. Choose it on Settings › General's **Data folder** row, with or without a Ledger open (see [Settings](settings.md#general-page)): go into the folder you want and press `ctrl-enter` or **Use …** (named for the folder). It applies at once and moves no files; `Esc` changes nothing. You can also set it with the `--data` flag or in the configuration file.

## Starting a new Ledger

In the desktop app, **`:new`** opens the file explorer in New mode. Browse to the folder you want, type a name in the **File name** field and press `Enter` or **Create**. You don't need to type `.pldb`: Create adds it if the name doesn't end in it. If a file of that name is already in the folder, the field says so and Create stays off until you pick another name. Nothing is ever overwritten.

Choosing the folder and name opens the **Create ledger** dialog, which shows the file you are about to write and has two stages. The first asks for the Ledger's base unit, the unit your accounts and totals are kept in. It can't be changed once an account uses it. The code, name and precision are prefilled from your Locale's currency (USD, GBP or AUD), and the type starts as Currency. Change any of them, for example to a share ticker or a coin, and the precision follows the type until you type your own. **Next** stays off while the code or name is blank or the precision isn't a whole number from 0 to 18. The second stage, **Ledger**, asks for the **Ledger name** (prefilled from the file name), the **Owner** (optional) and the month the **Financial year starts** (prefilled from your Locale). Create stays off while the name is blank or longer than 60 characters, and says why. **Back**, or `Esc` on this stage, returns to the first stage with what you typed kept. `Esc` or **Cancel** on the first stage writes nothing, leaves no file and takes you back to the explorer.

Create writes the new Ledger file and opens it on the Dashboard with a "Created ledger" Toast. If a Ledger was already open, its changes are saved and the new one takes its place. If the file can't be written, for example because one of that name has appeared since or the folder isn't writable, an error Toast says why, no file is left behind, the dialog stays open and whatever was open stays open.

A new Ledger is empty apart from what every Ledger starts with: the Personal institution (with no usual unit), your base unit, an empty Personal spending budget in it and the default document types. There is no sample data, and no categories, payees or tags. Opening a file never creates or completes a Ledger: if a file has no base unit, budget or document type, for example because creating it was interrupted, an error Toast says it isn't a complete Ledger, and you can create it again.

In the terminal app, `:new` creates the same Ledger without a dialog: the Ledger name is the file name without its extension, there is no Owner, the base unit is your Locale's currency and the Financial year starts in your Locale's month. Change any of them afterwards on Settings › Ledger.

## Quitting

In both apps, press **`ctrl`+`w`** or type **`:exit`** in the command box. In the desktop app you can also close the window like any other app.

## Changing the keys

If you use the terminal app, you can change the keys for going back, opening help and opening the command box in your config file. See [Settings](settings.md) for where that file lives.

The desktop app doesn't have this yet. The other keys, such as `g` for jumping and `q` for quitting, are fixed for now.

## For developers

Curious how the keys are built, or planning to change them? See [Navigation and keyboard grammar: design](navigation-design.md).
