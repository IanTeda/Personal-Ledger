# Settings

Personal Ledger has two types of configurations: static and dynamic. Static configurations are needed to bootstrap or start the application, are not intended to change often, or are system-space or user-space configurations applied across different ledger files. Static configurations live in configuration files. Dynamic configurations aren't needed to bootstrap the application, change often, and can be set and updated within the application itself. They are also synced with the Personal Ledger file `.pldb`.

## Static Configuration Files

Personal Ledger looks for static configuration files in multiple locations. It uses a layered configuration approach with a defined precedence hierarchy to support different deployment scenarios. The next sections describe that hierarchy in detail.

## Configuration Hierarchy

Personal Ledger looks for and loads configuration files in an order of precedence. If it finds a configuration file in a location, it parses it and uses the settings it finds. If it finds a subsequent file with higher precedence and a conflicting setting, it will supersede that setting with the one from the higher-precedence configuration file.

Personal Ledger uses the following order of precedence, from lowest to highest. 

1. Built-in Defaults (lowest precedence).
2. System Configuration
  * Platform-specific system-wide config directory
  * Linux: /etc/personal-ledger/personal-ledger.conf
  * macOS: /Library/Preferences/personal-ledger/personal-ledger.conf
  * Windows: %ALLUSERSPROFILE%\personal-ledger\personal-ledger.conf
3. User Configuration
  * Platform-specific user config directory
  * Linux/macOS: ~/.config/personal-ledger/personal-ledger.conf
  * Windows: %APPDATA%\personal-ledger\personal-ledger.conf
  * The file Settings writes; every source below this one outranks it
4. Executable Directory
  * Configuration file in the same directory as the binary
  * Useful for portable applications
5. Current Working Directory
  * File: config/personal-ledger.conf, read only when --config/-c isn't given
  * Allows project-specific overrides when running from a directory
6. Explicit Configuration File
  * The file pointed to by --config/-c, if given (still layered in below Environment
    Variables, same as every other file source above)
7. Environment Variables
  * Prefix: PERSONAL_LEDGER_
  * Named PERSONAL_LEDGER_<SECTION>__<KEY>, after the key's section
  * Example: PERSONAL_LEDGER_LOGS__LOG=debug
  * Example: PERSONAL_LEDGER_GENERAL__TOASTS=false
  * Example: PERSONAL_LEDGER_SYNC_SERVER__DATABASE_URI=sqlite:/tmp/test.db
  * Use double underscores (__) to separate nested keys
8. Explicit Command Line Flags (highest precedence)
  * --data/-d, --file/-f and --locale override their `[General]` key, and --log/-l the
    `[Logs]` key, applied after every source above (including Environment Variables)

## INI Configuration Format

Personal Ledger uses the INI (Initialisation) file format for static configuration files. INI is a simple, human-readable format consisting of sections, keys, and values.

### Basic Syntax

* Sections: Enclosed in square brackets [], e.g., [General]
* Keys and Values: key = value, e.g., log = "debug"
* Comments: Lines starting with # or ; are comments.
* Case Sensitivity: Section names are case-insensitive, and `-` and `_` are interchangeable (e.g., [Sync-Server], [sync-server] and [sync_server] are equivalent)

Example Structure

# This is a comment
[SectionName]
key1 = "string value"
key2 = 42
key3 = true

### Rules

* Section names should be descriptive and contain only alphanumeric characters, underscores, and hyphens.
* Keys should use lowercase with underscores (snake_case)
* String values should be quoted when they contain spaces or special characters.
* Boolean values: true or false 
* Numeric values: integers or floats as appropriate.

## Section Names

Configuration sections group related settings together. The application currently supports:

* [General]: the keys Settings › General shows: on_start, start_view, toasts, locale, data and file.
* [Display]: the keys Settings › Display shows: colour_theme, colour_appearance, date_style, row_density, status_glyphs, start_sidebar_minimised, hint_bar and terminal_colours.
* [Logs]: the keys Settings › Logs shows: log and log_file_path. Read by all three binaries, the Sync Server included.
* [AI-Assistants]: whether the Assistant server runs, enabled, which Settings › AI assistants switches, and the port it listens on, port. Read by both apps.
* [Price-Source-*]: this device's Price Sources and their API keys, one section each, written by Settings › Price Sources in the Desktop app, and by the TUI's Units page until its redesign (#805). Read by bin-tui and bin-desktop.
* [Keybindings]: Navigation and action keybindings.
* [Theme]: Colour Role overrides laid over the chosen Colour Theme, with [Theme.Light] and [Theme.Dark] for one Colour Variant. Read by bin-tui and bin-desktop.
* [Sync-Server]: Sync Server-specific settings (bind address). This is the Sync Server binary's own section, not Settings › Sync server, which is kept in the Ledger. Only bin-sync-server uses the configuration settings. Both bin-tui and bin-desktop Sync Server settings are dynamic and thus use settings pulled from the database.

### General Section

The [General] section holds the keys Settings › General shows (ADR-0057). They belong to the computer you are on and never sync. The configuration file itself is chosen only with `--config/-c`; a `config` key in a file is ignored, since a file that names another file is circular.

```bash
personal_ledger --config/-c '~/.config/personal_ledger.conf'
```

__on_start:__

Which Ledger the app opens as it starts: `reopen` opens the one open when you last quit, or none if none was, and `none` starts with no Ledger open. A file named by `file` or `--file` opens instead. Settings › General in the TUI writes it.

* Type: String, `reopen` or `none`
* Default: reopen
* Environment Variable: PERSONAL_LEDGER_GENERAL__ON_START

__start_view:__

The View the app lands on as it starts: `dashboard`, `last` (the View showing when you last quit), `settings`, or a noun such as `bills` or `tags`. A View that needs a Ledger lands on the Dashboard's no Ledger open content when none is open, and a noun the app doesn't have (the TUI's `units` in the Desktop app, the Desktop's `bills` in the TUI) lands on the Dashboard. Settings › General writes it in both apps.

* Type: String, `dashboard`, `last`, `settings` or a noun
* Default: dashboard
* Environment Variable: PERSONAL_LEDGER_GENERAL__START_VIEW

__toasts:__

Whether Toasts show (see Toasts below). Errors show either way. Settings › General in the TUI writes it.

* Type: Boolean
* Default: true
* Environment Variable: PERSONAL_LEDGER_GENERAL__TOASTS

__locale:__

The Locale the Client uses for its text, numbers, dates and currency amounts, as a BCP-47 language tag. Per Client and never synced; a change applies at the next start. The Desktop's Settings › General writes it, and its **System** removes the key so the operating system's Locale applies. `lib-config` only resolves the request and reports where it came from -- `lib-locale` decides which Locale is actually used, so a well-formed tag it doesn't support (for example `fr-FR`) is passed through unchanged and negotiated there.

* Type: String (Optional)
* CLI Flag: --locale (long form only)
* Environment Variable: PERSONAL_LEDGER_GENERAL__LOCALE
* Valid Values: any well-formed BCP-47 tag, stored in canonical casing (`en-gb` becomes `en-GB`). A malformed value is a startup error. There is no `system` keyword: leave the key unset to follow the operating system.
* Default, in order:
  1. The value from the configuration files, environment variable or `--locale`
  2. The operating system's Locale, when it is a usable tag (`C` and `POSIX` are ignored)
  3. "en-US"

Example:

```ini
[General]
locale = "en-GB"
```

```bash
personal_ledger --locale 'en-GB'
```

The Sync Server ignores this setting.

__data:__

The folder `:open` and `:new` start in, where you keep your Ledger files. Give a full path, such as `/home/ian/Documents/Personal Ledger`, or one relative to the folder the app starts in, such as `./data`. A leading `~` is not expanded, since it is a shell shorthand and not something every operating system has: `~/Documents` names a folder called `~` in the folder the app starts in. The same holds for `file`. If the folder isn't there, `:new` makes it, with any missing folders above it, before it creates the Ledger file.

* Type: String
* CLI Flags: --data/-d 
* Environment Variable: PERSONAL_LEDGER_GENERAL__DATA
* Default:
  * Defaults to the users `document` folder

Example:

```ini
[General]
data = "/home/ian/Documents/Personal Ledger"
```

```bash
personal_ledger --data/-d '/home/ian/Documents/Personal Ledger/'
```

__file:__

An explicit override: open this Ledger file at start, whatever `on_start` says. Leave it unset to let On start decide, which by default reopens the Ledger that was open when you last quit, or starts with no Ledger open if none was. Set it with `--file/-f` for a one-off run on another Ledger.

* Type: String (Optional)
* CLI Flags: --file/-f 
* Environment Variable: PERSONAL_LEDGER_GENERAL__FILE
* Default: none

Example:

```ini
[General]
file = "/home/ian/Documents/Personal Ledger/My-Personal-Ledger.pldb"
```

```bash
personal_ledger --file/-f '/home/ian/Documents/Personal Ledger/My-Personal-Ledger.pldb'
```

The TUI and the Desktop app both read on_start, start_view, toasts and the Colour Theme, Appearance and date style below, and both write them from Settings, so a change in one is the other's the next time it starts. A value a key doesn't take, such as `on_start = sometimes`, stops the app starting with an error naming it.

Example:

```ini
[General]
toasts = false
on_start = none
start_view = last

[Display]
colour_theme = nord
colour_appearance = dark
date_style = iso
```

### Display Section

The [Display] section holds the keys Settings › Display shows. `hint_bar` and `terminal_colours` are read only by the TUI, `row_density` only by the Desktop app.

__colour_theme:__

The Colour Theme to draw in, by its id: `modernist`, `high_contrast`, `catppuccin`, `gruvbox` or `nord` (see Colour Theme and Colour Appearance below). Leave it unset for Modernist. An id this release doesn't know draws Modernist and is kept, so a newer release's Colour Theme survives. Settings › Display in the TUI writes it.

* Type: String (Optional)
* Default: unset (Modernist)
* Environment Variable: PERSONAL_LEDGER_DISPLAY__COLOUR_THEME

__colour_appearance:__

Which version of the Colour Theme to draw: `light`, `dark` or `system`, which follows your computer or terminal. Settings › Display in the TUI writes it.

* Type: String, `light`, `dark` or `system`
* Default: system
* Environment Variable: PERSONAL_LEDGER_DISPLAY__COLOUR_APPEARANCE

__date_style:__

How dates show: `short`, `medium` or `long` pick one of your Locale's date forms, `iso` shows `2026-07-01` whatever the Locale, and `default` uses the Locale's usual form. Settings › Display in the TUI writes it.

* Type: String, `default`, `short`, `medium`, `long` or `iso`
* Default: default
* Environment Variable: PERSONAL_LEDGER_DISPLAY__DATE_STYLE

__row_density:__

Desktop only. How tightly the Desktop spaces the rows of its tables, such as Transactions: `compact`, `regular` or `roomy`. Settings › Display in the Desktop app writes it. The TUI ignores it.

* Type: String, `compact`, `regular` or `roomy`
* Default: regular
* Environment Variable: PERSONAL_LEDGER_DISPLAY__ROW_DENSITY

__status_glyphs:__

`unicode` draws status glyphs such as `●`, `◐` and `⚑`; `ascii` draws plain stand-ins such as `x`, `o` and `!`, for a font that lacks them. Settings › Display writes it in both apps, so a choice in one is the other's the next time it starts. The Desktop draws with it; the TUI saves it but doesn't draw with it yet (see Heads up under The Settings screen in the TUI).

* Type: String, `unicode` or `ascii`
* Default: unicode
* Environment Variable: PERSONAL_LEDGER_DISPLAY__STATUS_GLYPHS

__start_sidebar_minimised:__

Desktop only. When true, the Desktop starts with the primary rail collapsed at Large and X-Large window sizes, where it is otherwise expanded. Settings › Display in the Desktop app writes it, and it applies the next time the app starts: changing it, or undoing the change, leaves the rail as it is now. `b` still opens or collapses the rail for the current window size. The TUI ignores it.

* Type: Boolean
* Default: false
* Environment Variable: PERSONAL_LEDGER_DISPLAY__START_SIDEBAR_MINIMISED

__hint_bar:__

TUI only. When false, the footer shows only the mode (`NORMAL`, `INSERT` …) and not the keys the screen takes. Settings › Display in the TUI changes it at once and writes it. The Desktop ignores it.

* Type: Boolean
* Default: true
* Environment Variable: PERSONAL_LEDGER_DISPLAY__HINT_BAR

__terminal_colours:__

TUI only. When true, the TUI ignores the Colour Theme and any `[theme]` overrides and draws in the terminal's own ANSI colours, so your terminal theme wins. Per Client and never synced. Settings › Display in the TUI changes it at once and writes it to your own file (see The Settings screen in the TUI). The Desktop ignores it.

* Type: Boolean
* Default: false
* Environment Variable: PERSONAL_LEDGER_DISPLAY__TERMINAL_COLOURS

Example:

```ini
[Display]
terminal_colours = true
```

Example:

```ini
[Display]
status_glyphs = ascii
row_density = compact
hint_bar = false
```

### Logs Section

The [Logs] section holds the keys Settings › Logs shows. All three binaries read it, the Sync Server included.

__log:__

Controls the verbosity of logging output.

* Type: String
* CLI Flags:  --log/-l 
* Environment Variable: PERSONAL_LEDGER_LOGS__LOG
* Valid Values:
  * "trace": Most verbose, includes all internal debugging information
  * "debug": Detailed debugging information
  * "info": General information messages (default)
  * "warn": Warning messages only
  * "error": Error messages only
  * "off": No logging output
* Default: "info"

Example:

```ini
[Logs]
log = "debug"
```

```bash
personal_ledger --log/-l 'debug'
```

__log_file_path:__

Optional path to a file that log output should also be written to, in addition to the console. Parent directories are created if they don’t already exist.

* Type: String (Optional)
* Default: unset (console output only)
* Environment Variable: PERSONAL_LEDGER_LOGS__LOG_FILE_PATH

Example:

```ini
[Logs]
log_file_path = "/var/log/personal-ledger/personal-ledger.log"
```

### AI-Assistants Section

The [AI-Assistants] section holds the Assistant server switch and port (see AI assistants below). Both the Desktop app and the TUI read it.

__enabled:__

Whether the Assistant server starts with the app, the Desktop or the TUI. Settings › AI assistants' Server switch writes it.

* Type: Boolean
* Environment Variable: PERSONAL_LEDGER_AI_ASSISTANTS__ENABLED
* Default: false

__port:__

The port on `127.0.0.1` the server listens on. Settings › AI assistants' **Change port** writes it (see AI assistants below); while this environment variable or a flag sets it, Change port shows the override and writes nothing.

* Type: Integer
* Environment Variable: PERSONAL_LEDGER_AI_ASSISTANTS__PORT
* Default: 7421

Example:

```ini
[AI-Assistants]
enabled = true
port = 7421
```

### Price Source Sections

Each of this device's Price Sources is a section of its own, written whole when you add one, edit it or save its API key: by Settings › Price sources in the Desktop app (see Price sources page below), and, in the TUI only, by the Units page until its redesign (#805) ([Units](units.md)). They are the device's, never the ledger's, and never travel with it: a unit names its source, and reads *Not on this device* on a device without it. Don't edit them while an app is running, since it rewrites them from what it holds.

A built-in source, CoinGecko, Yahoo Finance or Frankfurter, has a section only once you rename it, change its Updates or save its key, headed by its fixed key, such as `[Price-Source-coingecko]`, over `name`, `updates` (`every_15_minutes`, `hourly`, `daily` or `manual_only`) and an optional `api_key`. A custom source's section is headed by a slug of its name, such as `[Price-Source-my-feed]`, and adds an optional `note` (where you look its price up, as text or a link) and its request: `address`, `request`, `price_path`, `key_placement` (`param` or `header`) and `key_name` when it takes a key, `headers` (each `Name: value`, separated by `\n`), and a history request's five `history_` keys when it has one. A custom source with none of the request's keys never fetches: its units are priced by hand and its `updates` only says when they are due. A section with some of the request's keys but not `address`, `request` and `price_path` is refused, as a header without its colon is. A custom source is known by its name, ignoring case and spaces at either end, so the same name on two devices is the same source.

API keys are kept here as plain text. A file holding a Price Source must belong to you with no access for anyone else (`chmod 600`, its folder `chmod 700`), or its sources are ignored and the Units page names the file and the command that fixes it. A source a file above yours sets (the system file, the executable-directory or working-directory file, or `--config`) can't be edited or deleted in the app, which names that file. Environment variables can't set a Price Source.

Example:

```ini
[Price-Source-coingecko]
name = "CoinGecko"
updates = every_15_minutes
api_key = "CG-your-demo-key"

[Price-Source-my-feed]
name = "My feed"
updates = daily
address = "https://prices.example.com"
request = "/quote/{symbol}"
price_path = "/price"

[Price-Source-house]
name = "House"
updates = manual_only
note = "The council's valuation notice"
```

## The Settings screen in the Desktop app

Settings in the Desktop app is paged: the Settings index, the list of its pages, or one page shows at a time, at every window size. Opening Settings for the first time shows the index, and choosing an entry opens that page; nothing scrolls from one section into the next. In a narrow (Medium) window the index and each page take the View in turn. In a wider (Large or X-Large) window the index is also docked down the left: while the index shows, nothing is selected in the docked list and the row under the index's cursor is tinted, and while a page shows, its entry is selected there. The page's heading is the breadcrumb **Settings › Page** at every window size: clicking **Settings** returns to the index with its cursor on that page, and `esc` does the same from the keyboard (shown as `esc settings` on the status line). Only in a Medium window does the breadcrumb carry a caret, which opens the page picker, like `p`. The index's own heading is a plain **Settings**. The index lists its pages in two groups:

- **This device:** General, Display, AI assistants, Price sources, Logs and About. These belong to the computer you are on and never sync.
- **This ledger:** Ledger, Units, Institutions, Accounts, Categories, Tags, Payees, Documents, Inventory, Sync server and Backups. These are stored in the open Ledger, or act on its file.

`j`, `k`, `[` and `]` run from the end of This device straight into This ledger, and the page picker lists the pages under the same two headings. The Desktop's History is the header's Undo list, not a Settings page (see History below).

With no Ledger open, `g` `s` and `settings` still open Settings, on the This device page you last left, or on the index with its cursor on General if you left a This ledger page. The This ledger pages are drawn dim. Choosing one says "No Ledger open: :open or :new first" and leaves you where you were. If the Ledger closes while a This ledger page is showing, Settings goes back to the index with the cursor on General. That covers `j`, `k`, `G`, `[`, `]`, a click, the picker and `settings units`.

Accounts, Categories, Tags and Payees live here rather than on the main rail. You reach them from the index, with `:settings accounts` (and likewise `categories`, `tags`, `payees`, `documents`, `inventory`), or with the Command alias `:<domain> settings` (`:accounts settings`, `:categories settings`, `:tags settings` and `:payees settings`), which runs the same Command. `:units settings` and `:institutions settings` open their pages the same way.

- Press `g` `s`, type `:settings` or click Settings on the main rail to come back to Settings as you left it: the page that was showing, with the keyboard in it, scrolled where you left it and with its row still selected, or the index with its cursor where it was. A page you left with the keyboard on the docked list takes the keyboard when you come back.
- Do any of the three while Settings is already showing to go to the index, its cursor on the page that was showing. `j` and `k` move the index's cursor; no page opens until you choose one.
- Press `enter` or `l`, or click an entry in either list, to open the page under the cursor with the keyboard in it. `:settings <page>` (such as `:settings units`), the page picker and a jump from another View to one of a page's records open that page straight away. Page keys such as `e` (edit), `d` (delete), `n` (new), `x` (remove) and `m` (merge) act on the open page. The pages' own actions are Commands too, each opening its page first: `:sync-server sync` (`s`) and `:sync-server edit` (`e`) on Sync server, `:backups create` (`B`), `:backups export` (`X`) and `:backups edit-git` (`e`) on Backups, and `:logs clear` (`c`) on Logs. Editing the Sync Server and Git backup aren't built yet, so those two say so. `:settings history` is listed too, but not yet built.
- `Esc`, `h` and the left arrow on a page go back to the index, at every window size. `Esc` backs out one step at a time: a dialog or search first, then the page back to the index.
- In a wider window, clicking an entry in the docked list while a page is showing opens that page and leaves the keyboard on the docked list, its entry selected. `j` and `k` then show each page in turn, `enter`, `l` or the right arrow move the keyboard into the page, and `Esc` goes back to the index. A narrow window docks no list, so there the page takes the keyboard.
- In the widest (X-Large) window the index also docks a detail pane at the right, which follows the index's cursor. Its **Page** block names the page under the cursor, says whether it belongs to this device or the Ledger, what it is for and its current values, read-only (a list page shows a count and one headline figure, such as the Accounts' net worth), with an **Open** button that opens the page as `enter` does. Its **This device or This Ledger** block says where each kind of setting is kept and whether it syncs. With no Ledger open, a This ledger page's pane shows no values, says "No Ledger open: :open or :new first" and its **Open** does nothing. The pane never takes the keyboard, and no pane shows while a page is open or in a narrower window.
- Back and Forward step through the pages you opened and the index, each a step of its own. Going to the index from a page (`Esc`, `h`, the left arrow, the **Settings** at the head of a page, or `g` `s`, `:settings` or the rail item while Settings shows) is a step: Back from the index shows the page you left, with the keyboard in it, and Back from a page you opened from the index shows the index, its cursor on that page. Coming back to Settings from another View with Back or Forward shows the index or the page that was showing. Each page shown while `j` and `k` step the docked list is a step too. Moving the index's cursor is not.
- The page you last had open, or the index's cursor, is remembered when you quit: starting the app on Settings opens that page with the keyboard in it, at its top. If nothing was remembered, Settings starts on the index with its cursor on General. Resizing the window keeps whatever is showing, the index or a page.

### General page

General holds what belongs to this device:

- **On start** chooses which Ledger the app opens as it starts: **Reopen last Ledger** (the default) opens the one open when you last quit, or none if none was, and **Start with no Ledger open** opens none. A file named by `--file` or `file` always wins. Starting never creates a Ledger file: if the file named is missing or won't open, an error Toast says so and the app starts with no Ledger open. It still remembers that Ledger, so the next start tries it again.
- **Start view** chooses the View the app lands on as it starts, after On start has opened a Ledger or none: **Dashboard** (the default), **Last view** (the View showing when you last quit), **Settings** (the page you last had open, with the keyboard in it, or the index on General if none was remembered), or **Transactions**, **Documents**, **Bills** or **Budgets**. Every View but the Dashboard and Settings needs a Ledger, so with none open the app lands on the Dashboard's no Ledger open content instead, and Settings shows the index with its cursor on General if the page you last had open is a This Ledger page. A `start_view` in `personal-ledger.conf` that isn't one of these, such as `cash` or the TUI's `units`, is named under the dropdown, which shows nothing chosen; `cash` still lands on its View, and a noun the Desktop doesn't have lands on the Dashboard.
- **Toasts** turns Toasts on or off (see Toasts below).
- **Language and region** chooses the Locale: **System** (the operating system's, named after it as `now en-AU`), **English (Australia)**, **English (United Kingdom)** or **English (United States)**. It is written to `personal-ledger.conf` at once, and **System** removes the `locale` key, but the Locale applies only when the app next starts, so until then a note names the one you chose and the one it still reads. When `--locale`, `PERSONAL_LEDGER_GENERAL__LOCALE` or a higher configuration file sets the Locale, your choice is still written to your file, kept for when the override is gone, and a note names the override and the Locale it reads.
- **Data folder** is where Personal Ledger looks for Ledger files (`.pldb`) and keeps Documents; `:open` and `:new` start there. **Change…** (or `enter` while it is focused) opens the file explorer to choose it: it opens in the current Data folder, `j` and `k` move between folders, `l` or `enter` goes into one, `h` or `backspace` goes up, and files are listed dimmed for what's there but can't be picked. **Use …** (named for the folder) (`ctrl-enter`) picks the folder you are in: it is written to `[General] data` at once, a Toast says "Data folder is now …", and the next `:open` or `:new` starts there. Nothing is moved, and an open Ledger stays open. `Esc` or **Cancel** changes nothing, and picking the folder already set writes nothing. When `--data`, `PERSONAL_LEDGER_GENERAL__DATA` or a higher configuration file sets the Data folder, your choice is still written to your file, kept for when the override is gone, and a note names the override and the folder `:open` and `:new` start in meanwhile.

Press `l` to move onto On start, `j` and `k` to move between On start, Start view, Toasts, Language and region and Data folder, and `h` and `l` to change the one you are on. Start view and Language and region are dropdowns: on either, `enter` (or a click on the field) opens its list on the current choice, `j` and `k` move through it, `enter` (or a click on an option) picks one and closes the list, and `esc` closes it without changing anything, leaving you on the page. `h` and `l` still step the choice with the list closed. In Language and region each option shows its code after its name, such as `English (Australia) · en-AU`. Beside the fields, the THIS DEVICE box shows the Ledger On start would reopen and the config file Settings writes to.

The Ledger page holds the Ledger's four Preferences: the Ledger name, the Owner, the month the Financial year starts and the Base unit. They are stored in the Ledger, so every device that opens it shares them. Beside the fields, the THIS LEDGER box shows the Ledger's real counts of accounts, transactions, units and institutions.

Press `l` to move onto Ledger name, and `j` and `k` to move between Ledger name, Owner, Financial year starts and Base unit. Ledger name and Owner are edited where they are: press `enter`, click the field or just start typing, and the status line says INSERT. `enter` saves, `tab` saves and moves to the next field, and `esc` throws your typing away; moving off the field any other way (a click elsewhere, another page, another View) saves it too. Spaces round the text are dropped, and saving what is already there changes nothing. A Ledger needs a name of at most 60 characters: a blank or longer name isn't saved and the field stays open for you to fix it, and leaving a blank name keeps the one it had. An empty Owner clears it. Financial year starts and Base unit are dropdowns: `enter` (or a click) opens the list, `j` and `k` move through it, and `enter` or a click on an option saves the one highlighted; `esc` or a click anywhere outside the list closes it without changing anything. The list opens over the page rather than pushing the fields below it down. Each save is one entry in History, so `u` undoes it. Changing the Financial year start moves every Financial Year derived from it (Bills' and Documents' years) at once, and is still that one History entry.

### History

A change you make on General or Display is one entry in History, and so is every change to the Ledger except Balance Checks (see Getting around). Press `u` to undo the newest entry, or `ctrl`+`r` to redo what you undid; the header's Undo list does the same for several entries at once. Undoing a General or Display change writes the earlier value back to `personal-ledger.conf` at once, by the same rules as any other change, so a value set by `--locale`, an environment variable or a higher configuration file still wins, and the Locale still applies only when the app next starts. History is in memory and keeps the last 50 entries: it is lost when you quit, and a Ledger's entries go when that Ledger closes. See [Getting around](getting-around.md#undo-and-redo).

### What the Desktop's Settings write to personal-ledger.conf

On start, Start view, Toasts, Language and region and Data folder on General, and Date format, Row density, Status glyphs, Start Sidebar minimised, Appearance and Colour Theme on Display, belong to this device, so the Desktop saves each to your `personal-ledger.conf` as you choose it, as `on_start`, `start_view`, `toasts`, `locale`, `data`, `date_style`, `row_density`, `status_glyphs`, `start_sidebar_minimised`, `colour_appearance` and `colour_theme` (see the Personal Ledger Section), and starts on them next time. The `toasts`, `theme` and `appearance` commands save too. It is the same file and the same keys the TUI writes, so a change in either app is the other's the next time it starts. Only the TUI ignores `row_density`, since it has no row spacing to choose, and `start_sidebar_minimised`, since it has no collapsible rail.

- The change applies at once, and the status line names the file it saved to: the one the THIS DEVICE box names. A save changes only that key's line and leaves the rest of the file as you wrote it.
- An environment variable, or a file that comes after yours in the Configuration Hierarchy, wins over your file. When one sets a key, the control says `Set by` and names it, and choosing another option changes nothing: the status line says what sets it, so change it there. Language and region and Data folder are the exceptions: they still write your file, and a note names the override.
- With no home folder to keep the file in, these settings can't be changed, and trying says so on the status line.
- Start Sidebar minimised is the exception to "applies at once": it saves and undoes at once, but the rail changes only the next time the app starts.

### Documents page

The Documents page is where you manage the list of Document types, the kinds your documents are filed under. A new ledger starts with Receipts, Statements, Tax, Insurance, Warranties & manuals, Contracts, Identity, Bills and Other. Like the rest of Documents, it runs on sample data for now, so nothing you change is saved.

The page is a table with a row per type: its name, what date it tracks (Renews, Ends, Expires, Revalue or none), how long before that date to remind you, whether it is tied to a financial year, and how many files it holds. The order of the rows is the order of the Type filter in Documents.

- Press `n` to add a type. A dialog asks for a name, what date it tracks, a reminder lead time and whether it is tied to a financial year. Names must be different from every other type, ignoring capitals.
- Press `e` to edit the selected type. Renaming a type keeps its files and any saved filters.
- Press `shift`+`j` or `shift`+`k` to move the selected type down or up. Documents shows its Type filter in the same order.
- Press `x` to remove the selected type. If it still holds files, you choose which type they move to (Other is pre-selected). Removing a type never removes a document.
- **Other** is the fallback type. You can rename and reorder it, but you can't remove it; pressing `x` on it tells you why.

A reminder only does something when the type tracks a date, and reminders don't notify you yet. Turning Financial year on or off changes what Documents shows for the type, not any document's date.

### Inventory page

The Inventory page is where you set up the things whose contents you keep a register of. A **Location** is one such thing, such as a house, a storage unit, a car or a boat, and each Location holds any number of **Areas**: a house's Kitchen and Garage, a ute's Cab, Tray and Toolbox. Each Location is one Inventory register, so its Areas become that register's area tabs, in the order shown here. Areas are one level deep: an Area never holds other Areas. The Locations and Areas you set up here are saved, so they are still there when you reopen the app. See [Inventory](inventory.md).

Settings sets up only a Location's name, its Unit and its Areas. A Location's address (for a vehicle, its registration) and its insurance cover are kept on its register in Inventory, and are edited there.

The page is one LOCATIONS list with a single NAME column, drawn like the Categories page. Each Location shows its name in bold and a short note of how many Areas and items it holds, for example "10 areas · 214 items". Locations are listed in the order you added them, and they all start collapsed. Expanding one shows its Areas indented under it, by name, in the order of the area tabs. The heading counts what you have, for example "3 locations · 14 areas · 241 items". With no Locations the list is replaced by "No locations yet. Press n to add one."

Rows have no buttons. Double-click a row to edit it, and right-click it for its menu: a Location's menu has **Add area…**, **Edit location…** and **Remove location…**; an Area's has **Edit area…**, **Move up**, **Move down** and **Remove area…**. `Esc` or a click elsewhere closes the menu. The **+** beside LOCATIONS adds a Location.

- Press `j` and `k` to move through the visible rows, Locations and the Areas of expanded Locations alike. `e` and `x` act on whichever row is selected.
- Press `→` to expand a collapsed Location, or to move to the first Area of an expanded one. Press `←` to collapse an expanded Location, or to move from an Area to its Location. Clicking the ▸/▾ beside a Location does the same; double-clicking a row doesn't expand it.
- Press `n` to add a Location. A dialog asks only for a name (unique across your Locations, ignoring capitals) and a fiat Unit. The Unit is fixed once the Location is added, because every value in it is in that Unit. The new Location opens expanded.
- Press `a` to add an Area to the selected Location, or to the Location of the selected Area. A collapsed Location expands so you see the new Area. Area names must be different within a Location, ignoring capitals, but two Locations can each have a Kitchen.
- Press `e` to edit the selected Location or Area. Editing a Location changes only its name, and keeps its address and cover. Renaming an Area keeps its items.
- Press `shift`+`j` or `shift`+`k` to move the selected Area down or up within its Location. They do nothing on a Location row or at the ends of the list.
- Press `x` to remove the selected row.
  - An Area with items asks which Area of the same Location takes them, with the one above pre-selected. A Location's only Area can't be removed while it holds items; the dialog tells you to add another Area first or remove the Location.
  - A Location that holds Areas or items asks you to type its name to confirm. Its Areas and items are removed with it, and any Document that linked to those items loses that link. The Documents and the transactions that bought the items are kept. You can remove your last Location.

### Logs page

The Logs page shows the Desktop's log as it is written, newest at the top: the last 1000 entries from this run, kept in memory on this device. It holds everything the terminal you launched from shows, including messages from the libraries the app is built on, plus the app's own `debug` entries. Nothing is read from or written to the log file here, and the list starts empty each time the app starts.

Each entry reads `[14:02:11] WARN  sync: retrying push attempt=2`: the local time, the level, the part of the app it came from, the message and any extra details. Long entries wrap. Errors and warnings are coloured.

The radios above the list choose how much to show: `error`, `warn`, `info` or `debug`, each including everything more serious. The list changes at once, including entries already shown. The page opens on your `log` level (see the Personal-Ledger Section below, with `off` showing as `error` and `trace` as `debug`), and the choice lasts until you close the app. The page records `debug` entries even when `log` is quieter, so you can switch to `debug` after something has gone wrong and still see what led up to it.

- Press `h` or `l` to choose a quieter or more detailed level. On this page `h` doesn't go back to the index; press `Esc` for that.
- Press `j` and `k` to scroll the list a line, `shift`+`j` and `shift`+`k` a page, and `shift`+`g` to jump to the oldest entry. While you are at the top, new entries appear as they arrive; if you have scrolled down, the list stays where you are.
- Press `c`, or click **Clear logs**, to empty the list. A dialog asks first; `Enter` clears and `Esc` keeps them. New entries keep arriving afterwards, and the console and log file keep their own copies.

With nothing captured yet the list says "No log entries yet." When entries exist but the level hides them all, it says how many are hidden and suggests a more detailed level.

### Price sources page

Settings › Price sources (`:settings price-sources`, under This device) lists where prices come from: the built-in sources, and any Custom source you added. It is in the Desktop app only; the TUI keeps its Price Sources on the Units page for now. The sources and their API keys belong to this device, in `personal-ledger.conf` (see Price Source Sections above), so the page works with no Ledger open, and every Ledger you open shares them. The heading says how many there are, such as *this device · 3 price sources*, and the status line names the configuration file.

The table lists NAME, SOURCE, VALUES and LAST UPDATED, sorted by name. With a Ledger open, VALUES lists the codes of its active units on each source (`—` when none) and LAST UPDATED is the newest last fetch among them; with no Ledger open both are blank. A unit picks its source in Edit unit on the Units page. Opening or closing a Ledger keeps the page and its selection; only VALUES, LAST UPDATED, the pane and Fetch now change.

- `n` adds a source, `e` edits the selected one and `d` deletes it, once you type its name back. A Custom source takes an optional Note under its name, and its request fields (Address, Request, Price path, Headers, Authentication and History) are filled in together or all left empty: left empty, the source never fetches, its SOURCE reads `—`, and Test and Fetch now aren't offered on it, so its units are priced by hand, and a unit on it that goes unpriced for twice the source's Updates interval shows the reminder *price due*. A request filled in only in part is refused, naming the field it lacks. Filling a request into such a source makes it fetch, and emptying a source's request makes it stop. Only a Custom source can be deleted; deleting one with no Ledger open warns that units linked to it in any Ledger will read *Not on this device* until you add it again.
- `t` tests the selected source in the background, its outcome a Toast: on the symbol of the first active unit that uses it when a Ledger is open, otherwise on a popular symbol for a built-in source. On a Custom source no unit uses, `t` opens its Edit dialog with the Symbol box ready for a symbol to test. A test writes nothing, and one still running when a Ledger opens or closes still lands.
- `f` fetches now: the price of every active unit of the open Ledger on the selected source. It needs a Ledger open, and on a source no unit uses it sends nothing and says so.
- Double-click a row to edit it, or right-click it for a menu of what it offers. The `:price-sources new`, `edit`, `delete`, `test` and `fetch` Commands run the same actions from anywhere, opening the page first; `:price-sources fetch` is unavailable with no Ledger open.
- In the widest (X-Large) window a detail pane docks beside the table: PRICE SOURCE (the selected source and its buttons), VALUES (its units, or *No Ledger open: VALUES shows an open Ledger's units.*) and ACTIVITY, what you did on the page this session, newest first, kept as Ledgers open and close. A fetch's line names the Ledger file it fetched into. Below X-Large these outcomes are Toasts instead.

## The Settings screen in the TUI

Settings in the TUI has the same two places as the Desktop: an index of pages and one page open. The index lists its seventeen pages in two groups:

- **This device:** General, Display, AI assistants, Logs and About. These belong to the computer you are on, never sync, and work with no Ledger open.
- **This Ledger:** Ledger, Units, Institutions, Accounts, Categories, Tags, Payees, Documents, Inventory, Sync server, Backups and History. These are stored in the open Ledger, or act on its file.

With no Ledger open, `g` `s` and `settings` still open Settings, on the page you last left if it is a This device page, otherwise on General. The This Ledger pages are drawn dim, and opening one, by `Enter`, `[` or `]`, the picker or `settings units`, says "No Ledger open: :open or :new first" and leaves you where you were.

- Press `g` `s`, or run `settings`, to open the index with the page you last left selected. `j` and `k` move through it, and `Enter` or `l` opens the page.
- Run `settings <page>` to open one page directly, for example `settings sync-server`. `Tab` completes the page's name.
- On a page, `[` and `]` step to the page before or after it. `Esc` goes back to the index with that page still selected, and `Esc` again leaves Settings.
- The hint bar at the bottom names every key the page takes, and only those.

How much shows at once depends on how wide your terminal is:

- **Under 160 columns**, the index and a page show one at a time. On a page, `p` opens a picker of every page over it.
- **160 columns and wider**, the index stays docked on the left beside the open page. `Esc` on the page moves you back to the index, and `p` does nothing, because every page is already in view.

Resizing keeps the page you are on, its selected row and where you were.

### Editing a field

General, Ledger and Display are lists of fields. Move to a field and press `Enter` to open it where it sits. `←` and `→` choose between its options, `j` and `k` move through a list such as the financial year's months, typing changes a text field, `Enter` saves, `Tab` saves and moves to the next field, and `Esc` keeps the old value. While a field is open the status line shows `INSERT`.

The **data folder** row (`data`) opens a folder picker with `enter` or its **[ change… ]** chip. The picker opens in the current Data folder: `j` and `k` move, `l` or `enter` goes into a folder, `h` or `backspace` goes up, files are dim and inert, `u` uses the folder shown (written to `[General] data` at once, with a Toast saying "Data folder is now …"), and `esc` closes it with nothing changed. Picking the folder already set writes nothing, and `--data` or `PERSONAL_LEDGER_GENERAL__DATA` still lets the file be written, with a note naming the override. `:open` and `:new` keep their typed paths. The **locale** row chooses `system` (which reads the operating system's Locale, shown as `now en-AU`) or one of the supported Locales, and `Enter` writes `[General] locale` at once, `system` removing the key. A Locale applies when Personal Ledger next starts, so a note says which one is in effect until then. `--locale` or `PERSONAL_LEDGER_GENERAL__LOCALE` outranks the file but the row still writes it, and its note names the override.

### On start

Settings › General's **on start** row chooses which Ledger the TUI opens as it starts: **reopen last ledger** (the default) opens the one that was open when you last quit, or none if none was, and **start with no ledger open** always starts with none. A file named by `--file` or `file` always opens instead. If the file won't open, an error Toast says so and the TUI starts with no Ledger open. Quitting after `close` forgets the last Ledger, so the next start has none to reopen.

Below the fields, the THIS DEVICE box shows the Ledger On start would reopen and the config file Settings writes to.

### Start view

Settings › General's **start view** row chooses the View the TUI lands on as it starts, after On start has opened a Ledger or none: **dashboard** (the default), **last view** (the View showing when you last quit), **settings** (the Settings index), or **units**, **accounts**, **categories**, **payees** or **tags**. Every View but the Dashboard and Settings needs a Ledger, so with none open it lands on the Dashboard's no Ledger open note instead. `last` remembers only those Views, so quitting from Help or a View not built yet starts on the Dashboard next time.

### What Settings writes to personal-ledger.conf

Every field on General and Display that you can change belongs to this device, so Settings saves it to `personal-ledger.conf` rather than the Ledger: On start, Start view and Toasts on General, and Appearance, Colour Theme, Date style, Terminal colours, Status glyphs and Hint bar on Display. Each saves as you choose it: `Enter` in an open field, `Enter` in the Colour Theme or Appearance list (`Esc` there saves nothing), `Enter` or `Space` on Toasts or Hint bar, or the `:toasts toggle` Command. Your choice is the TUI's on its next start; nothing else is kept for it.

- Settings writes only your own file: `~/.config/personal-ledger/personal-ledger.conf` on Linux, `~/Library/Preferences/personal-ledger/personal-ledger.conf` on macOS and `%APPDATA%\personal-ledger\personal-ledger.conf` on Windows. It creates the file and its folder if they don't exist. The note under Display's rows names the file.
- A save changes only that key's line in its section (`[General]` or `[Display]`), or adds one line if the key isn't there, adding the section too if the file has none. Your comments, the order of your keys and every other section are left as you wrote them.
- Every one applies as soon as you save, except Status glyphs (see Heads up). The status line names the file it saved to.
- With no user config folder to write to, these fields can't be changed here, and trying says so.
- An environment variable, or a file that comes after yours in the Configuration Hierarchy (beside the executable, `config/personal-ledger.conf` in the working directory, or `--config`), wins over your file. When one sets a key, its row says `set by` and names it, and Settings won't save the key, because the change would do nothing until that variable or file goes.

### Commands

Every Settings page and action can also be run by name from the command popup. The full list is the [Command reference](commands.md); these are the Settings ones:

| Command | What it does |
| --- | --- |
| `settings` | Opens the index. |
| `settings <page>` | Opens one page (`settings general`, `settings display`, `settings logs`, `settings backups`, `settings sync-server`, …). |
| `sync-server sync` | Syncs with the Sync Server now (not built yet). |
| `sync-server edit` | Opens the Sync Server's Edit dialog. |
| `backups create` | Backs up the Ledger now (not built yet). |
| `backups export` | Exports the Ledger as CSV (not built yet). |
| `backups edit-git` | Opens Set up Git backup. |
| `colour-theme <name>` | Uses a Colour Theme. |
| `colour-appearance <choice>` | Uses the Light, Dark or System appearance. |

A Settings field is edited on its page: there is no command that sets one by name. `sync-server` and `backups` open their page first, so `Esc` afterwards takes you back to the index with that page selected.

### Heads up

- Status glyphs is saved and shown on its row, but the TUI still draws Unicode glyphs either way: it doesn't read the setting yet.
- Turning Terminal colours off again while the app runs draws the Colour Theme, but System appearance can't follow your terminal's background until a restart: the TUI checks the background only at start-up, and skips the check while Terminal colours is on.
- The TUI has no History yet: `u` and `ctrl`+`r` on its History page say they are not built yet. Undo and Redo work in the Desktop app (see History below).

## AI assistants

An AI assistant, such as Claude Code, can read your open Ledger through a server Personal Ledger runs on your own computer, at `http://127.0.0.1:7421/mcp`. It reaches only that address on this computer, and only with a token you give it. With no Ledger open, every tool that reads a Ledger says so rather than answering; `read_log`, which reads this device's log, still answers an assistant with Log Access.

The page is in both apps. In the Desktop app and in the TUI, Settings › AI assistants (`:settings ai-assistants`, under This device) runs the server and keeps the assistants:

- **Server**: the switch, `s` or `:assistants server`, turns the server on or off and saves `enabled` to `personal-ledger.conf`. Switched on, it starts with the app; if it can't, an Error Toast says why and the page shows the reason. Opening, switching or closing a Ledger changes what it reads at once, with no restart.
- **Reachable from** reads **This device only**: assistants on this computer can connect, and nothing on your network can. The server always listens on this computer alone; listening on a network needs encryption and connection rules that aren't built.
- **Port** is the port the server listens on (7421 unless you change it), and **Address** the full URL to paste into an assistant, `http://127.0.0.1:<port>/mcp`.
- **Change port** (`:assistants port`, or click the Port row in the Desktop app; there is no letter key) takes a whole number from 1024 to 65535. A number outside that range, anything that isn't a number, and the port the server already uses are refused under the field. Because every assistant's saved address holds the port, the dialog warns that each one changes. With the server on, **Save** binds the new port before letting go of the old one: if it's free, the server moves there (requests still open on the old port end), the port is saved to `personal-ledger.conf`, and a Success Toast (or an ACTIVITY line while the pane is docked) tells you to update each assistant's address. If another program has the port, nothing changes, the server stays on the old port, and the dialog says why. With the server off, **Save** only saves the port. While `PERSONAL_LEDGER_AI_ASSISTANTS__PORT` or a flag sets the port, the dialog names it, the field can't be changed and there is nothing to save; unset it to change the port here. **Cancel** or `Esc` changes nothing.
- **Add**: the **+**, `n` or `:assistants new` names an assistant. The name is fixed once added, and no other assistant on this device may have it (case and surrounding spaces are ignored); to rename one, Revoke it and add it again. Create shows its address and token once, with **Copy token**; give both to the assistant, for example with `claude mcp add`. Add grants nothing: what the assistant may do is set per Ledger on Settings › Permissions (see Permissions below).
- **Revoke** (`x`) cuts an assistant off at once. It removes only the assistant from `personal-ledger.conf`; each Ledger keeps its Permission for that name, so an assistant added again under the same name gets it back. In the Desktop app, right-click a row for its menu, **Rotate token…** or **Revoke assistant…**; `Esc` or a click elsewhere closes it. There is no Edit: the name is fixed, and the access and Approve changes live on each Ledger's Permissions page.
- **Overrides**: an assistant can also be defined in a configuration file above your own, such as a system-wide one. The page tags it **set by** that file's path, and refuses Rotate token and Revoke for it, since your file doesn't hold it; change it in that file. A higher file that names the same assistant replaces its whole entry, never key by key.
- **Rotate token** (`r` or `:assistants rotate`, on the selected assistant or the one you name) replaces an assistant's token, for example when it has leaked or you are moving the assistant to another computer. Confirm with **Rotate** and the current token stops working at once, with no grace period: requests running with it end, and changes it was waiting for you to approve are void. The new token then shows once, as after Create, with **Copy token**; paste it into the assistant's settings. The name, access, Approve changes, Added and Last used stay as they were. **Cancel** or `Esc` before **Rotate** changes nothing. It works with the server on or off. It is also in the Desktop app's row menu, as **Rotate token…**, and in the detail pane, as the **Rotate token** button.
- **Log access** (`L` or `:assistants log [assistant]`, on the selected assistant or the one you name, Desktop app only) lets an assistant read this device's log, to help diagnose a failure (see Log Access below). It is off for a new assistant. In the detail pane it is the **Log access** row and its toggle. The change is saved to the assistant's entry in `personal-ledger.conf` and lands as a Success Toast, or an ACTIVITY line while the pane is docked; an assistant set by another file is refused with an Info Toast naming the file. While it is on, the assistant's ACCESS on Settings › Permissions ends `· log`.
- **Detail pane**: in the Desktop app's widest (X-Large) window, the page docks a detail pane at the right that follows the selected assistant, by `j`/`k` or a click. **ASSISTANT** shows its name, when it was added, where it comes from (**From**: your configuration file, or the path of the file that sets it) its address (`http://127.0.0.1:7421/mcp` while the server is on, otherwise Off or Not running) and its **Log access** with its toggle (none for an assistant set by another file), with a line saying what it may do is set per Ledger, on This Ledger › Permissions. Its **Rotate token** and **Revoke** buttons open the same dialogs as `r` and `x`; an assistant set by another file has no buttons. With no assistants, **SERVER** shows the server's state, port and address instead, with an **Add** button. **ACTIVITY** lists this session's outcomes on the page, newest first (an assistant added, saved or revoked, a token rotated, Log Access turned on or off, the server switched on or off, the port changed). While the pane is docked these land there instead of raising a Toast, since the pane is already in view; errors still toast. In a narrower window there is no pane and they toast as before.

In the TUI, reach the page with `:settings ai-assistants` or from the Settings index, then use these keys on it: `s` switches the server on or off, `n` opens Add (type the name, then `Enter` to create), `x` revokes the selected assistant, `r` rotates its token, `:assistants port` opens Change port (type the port, then `Enter`), and `j`/`k` move the selection; `Esc` cancels a dialog. After Create or Rotate, the address and token show once and `c` copies the token. The `:assistants` Commands run in both apps, except `:assistants log`, which the TUI lists as not yet built since it keeps no log; the mouse is Desktop only.

The assistants are kept in this device's `personal-ledger.conf`, by name, each as an `[AI-Assistant-<slug>]` section that holds only a hash of its token, and its Log Access (`log_access`) once you have set it. The page writes them; you needn't edit them by hand.

### Log Access

Log Access lets an assistant read this device's log, the one Settings › Logs shows, so it can help you work out why something failed. It belongs to this device, not to a Ledger: it is kept with the assistant in `personal-ledger.conf` as `log_access = true`, works with or without a Ledger open, and is never part of a Ledger's Permission. It is off until you turn it on, and you turn it on per assistant. While it is on, the assistant has the `read_log` tool (see the tool table below), which reads the newest entries of the log at a level you or it choose; while it is off the assistant isn't shown the tool. Reading the log is no use of a Ledger, so it doesn't change a Permission's Last used. The log can hold other libraries' output and file paths, such as your Ledger's path; Personal Ledger's own lines never hold amounts or names. Turn it off again when you are done. The TUI keeps no log, so it has no Log Access.

### What Assistant Access is

Assistant Access lets an AI assistant work with your open Ledger without you copying figures into a chat. Nothing leaves your computer through Personal Ledger: the server listens only on this computer, and each assistant needs its own token. You decide, per Ledger and per domain, whether an assistant sees nothing (Off), can read (Read) or can read and change (Read & write). A new assistant is Off everywhere until you set it. Revoking an assistant ends its access at once, and rotating its token stops the old token at once.

### Access per domain

Each assistant has one level on each Ledger for each domain that offers tools: Accounts, Bills, Budgets, Categories, Payees, Tags and Transactions. Off hides the domain's tools from the assistant entirely. Read shows the reading tools. Read & write adds the changing tools, and is dim for a domain with none (today Accounts and Transactions). The ACCESS column on the page summarises each assistant's levels on the open Ledger.

### Undoing an assistant's change

Every change an assistant makes is one History entry named for it, so in the Desktop app `u` undoes it and `ctrl`+`r` redoes it, as for any change of your own (see History below). A Toast names the change as it happens. The TUI keeps no History, so there you undo the change by hand.

### The ownership check

On Linux, Personal Ledger only reads assistants from a configuration file that is yours: it belongs to you (or to one of your groups, which may then read and write it), no other user has any access to it, and neither it nor its folder is a symlink. The check runs every time the app starts, on `personal-ledger.conf` and on every other configuration file that holds an assistant. A file that fails gives no assistants: the app still starts and loads the rest of its settings, the server stays off if no assistant is left, Add is unavailable, and an Error Toast and the page name the file and the fix. Personal Ledger never changes the permissions itself. Run the commands it shows, for example:

```sh
chmod 700 ~/.config/personal-ledger
chmod 600 ~/.config/personal-ledger/personal-ledger.conf
```

A `personal-ledger.conf` readable by others, as many are by default (`0644`), fails the check on the first start after upgrading, until you run these. Personal Ledger creates a new file `0600` and keeps an existing file's mode when it rewrites it. Windows has no such check.

Assistants from the earlier `assistants/` folder aren't carried over: add them again.

### Connecting an assistant

Create shows the address and the token once. Copy the token then: it can't be shown again, only replaced with a new one through **Rotate token**.

For Claude Code, run this with your token:

```sh
claude mcp add --transport http personal-ledger http://127.0.0.1:7421/mcp --header "Authorization: Bearer plk_your_token"
```

Claude Desktop reaches a server through `mcp-remote`. Add this to its `claude_desktop_config.json`, with `--protocol auto` so approvals pass through to its window:

```json
{
  "mcpServers": {
    "personal-ledger": {
      "command": "npx",
      "args": ["mcp-remote", "http://127.0.0.1:7421/mcp", "--protocol", "auto", "--allow-http", "--header", "Authorization:${AUTH}"],
      "env": { "AUTH": "Bearer plk_your_token" }
    }
  }
}
```

If Claude Desktop doesn't show the approval, set the assistant to **Don't ask**, or use Claude Code. The address and port are the ones the page shows, so use those if you changed the port.

An assistant reads, and where a domain allows it changes, through tools, each belonging to one domain. What it may use is set per Ledger and per domain, on Permissions: at Read it sees the domain's reading tools, and at Read & write its changing tools too. Read & write is offered only for a domain with a changing tool, today the Categories, Payees, Tags, Budgets and Bills:

| Tool | Domain | Returns |
| --- | --- | --- |
| `ledger_overview` | Accounts | The base Unit, today's date, how many Accounts there are of each Account Kind, and the Net Worth as the Accounts page shows it: one figure in the base Unit, with other Units listed and never summed |
| `list_accounts` | Accounts | Every Account, with its Account Kind, Institution, Unit and its Balance, Outstanding Principal or Quantity, signed as stored |
| `list_categories` | Categories | Every Category as a tree, each parent before its children, with its Category Type and its parent's id |
| `add_category` | Categories | Adds a Category under a parent or at the top level, as the Add category Dialog does but with no monthly budget, and returns it with `changed` |
| `rename_category` | Categories | Renames a Category, as the Edit category Dialog does, and returns it with `changed` |
| `list_payees` | Payees | Every Payee, A to Z, retired ones included, with its Payee Aliases and default Category |
| `add_payee` | Payees | Adds a Payee, with optional Payee Aliases and default Category, as the Add payee Dialog does, and returns it with `changed` |
| `edit_payee` | Payees | Renames a Payee, replaces its Payee Aliases or changes its default Category, changing only the fields sent, as the Edit payee Dialog does, and returns it with `changed` |
| `list_tags` | Tags | Every Tag, A to Z, retired ones included |
| `add_tag` | Tags | Adds a Tag, with an optional colour, as the Add tag Dialog does, and returns it with `changed` |
| `edit_tag` | Tags | Renames or recolours a Tag, changing only the fields sent, as the Edit tag Dialog does, and returns it with `changed` |
| `search_transactions` | Transactions | Transactions with their Splits, filtered by date range, Account, Category (its descendants included), Payee, Tag, Transaction Status, memo text and amount range, newest first, 100 to a page and 500 at most, with how many match in all |
| `spending_totals` | Transactions | Totals of the Splits over a date range of at most 5 years, grouped by Category, Payee, Tag or month, one total per Unit |
| `budget_month` | Budgets | One Budget's figures for one month, the default Budget when none is named, as the Budgets page's Progress tab shows them: each Category's Budget Amount with what carried in, the amount spent, the Known Costs and what remains, with the month's totals |
| `set_monthly_limit` | Budgets | Sets a leaf expense Category's monthly Budget Amount from this month onward in the default Budget or one named, or stops budgeting it, as the Add and Edit category Dialogs do, and returns its Budget Amount this month with `changed` |
| `bills` | Bills | The Bill Schedule entries due in a date range of at most 5 years, each with its Bill Plan, Amount and status (Upcoming, Due, Overdue, Paid or Skipped) as of today |
| `match_bill` | Bills | Matches an open Bill Schedule entry (its Bill Plan's id and due date) to the Split that paid it (its Transaction's id and the Split's `index`), as the Match existing transaction Dialog does, and returns the entry as `bills` reads it with `changed` |
| `skip_bill` | Bills | Skips an open Bill Schedule entry, as the Skip dialog does, and returns it with `changed`; one already skipped is left as it is |
| `unskip_bill` | Bills | Undoes a skip, returning the entry to the status its due date gives it, and returns it with `changed`; a paid entry is refused |
| `read_log` | Log Access (this device) | The newest `limit` entries of this device's log (200 by default, 1000 at most) at `level` or more serious (`error`, `warn`, `info` by default, or `debug`), oldest first, each with its local time, level, target, message and fields. Desktop app only; set by the assistant's Log Access, not by Permissions, and answers with or without a Ledger open |

### Permissions

Settings › Permissions (`:settings permissions`, under This Ledger, in both apps) sets what each assistant may do with the open Ledger. It lists every assistant on this device and every assistant the Ledger has a Permission for but this device doesn't know, tagged **not on this device**. Each is Off until you set it.

- Select an assistant (`j`/`k`, or a click), then `tab` to its domains. `j`/`k` move between domains and `←`/`→` step the level through Off, Read and Read & write. Read & write is dim for a domain with no changing tool.
- **Approve changes** (`a`, `:permissions approve`) is **Ask each time** (the default) or **Don't ask**; it is dim until some domain is on Read & write. With **Ask each time**, the assistant asks you in its own window before each change. With **Don't ask**, a warning shows and the assistant's ACCESS ends `· no ask`.
- **Remove from this Ledger…** (`x`, `:permissions remove [assistant]`) deletes the assistant's Permission from this Ledger, so it is Off again here.
- Permissions belong to the Ledger and sync with it; the assistant's name and token don't, so the same name on two devices is the same assistant, each device with its own token. Last used is per Ledger, and recorded at most once a day.
- With no Permission for an assistant on the open Ledger, it lists no tools, its connection says this Ledger doesn't allow it, and every call it makes is refused with that reason. A domain set Off simply has no tools for it.
- Each change here is a History entry in the Desktop app, so `u` undoes it.

### Heads up

- A change an assistant makes runs in the app as if you had made it, on the Ledger open now, and raises an Info Toast naming the assistant, such as "Claude Code added Tag holiday". In the Desktop app it is a History entry with that name, so `u` undoes it; the TUI keeps no History. A change for a Ledger that is no longer open is refused, and one the app doesn't answer within 30 seconds isn't made.
- An assistant changes one thing per call, and never deletes, merges or deactivates anything.
- On **Ask each time**, each change is approved on its own. The approval names the change and the open Ledger, lasts 10 minutes and can be used once; turning the server off and on voids every approval still open. A change you decline isn't made, and the assistant is told not to try it again unless you ask. A change approved for one Ledger isn't made once another is open.
- An assistant on **Ask each time** whose app can't show an approval (MCP form elicitation) is refused each change, with a message telling you to set **Don't ask** for it or use an app that can. To approve, the assistant's app must speak MCP protocol 2026-07-28 or later with form elicitation; an older one is refused every change, so choose **Don't ask** or a newer app. In `claude -p` and other runs with no window, no approval can show.
- The server serves at most four tool calls at once. A call that finds it busy for 10 seconds is told so, and the assistant can try again.

## Toasts

A Toast is a short message in the bottom-right corner that tells you how something turned out, for example "Deleted tag Food". You can turn Toasts off from Settings. In the Desktop app go to General, where an On / Off switch sits under On start; in the TUI go to General, move to the Toasts row and press `Enter` or `Space` to flip it. From the command box you can also run `toasts toggle`, which flips it.

With Toasts off, the message shows on the status line at the bottom instead, for as long as the Toast would have shown. Errors still appear as Toasts either way, so you never miss one; the note beside the row says so.

To see what each kind of Toast looks like, in the Desktop app click **Test** beside the On / Off switch, or press `t` while the Toasts row is selected, or run `toasts test` from the command box anywhere. One Toast of each kind appears a second apart: Success, Info, Warning, then Error. At most three show at once, so the Error pushes out the Success; the Toast history keeps all four. With Toasts off, the first three show on the status line in turn and only the Error appears as a Toast.

One key goes with Toasts, set in the Keybindings Section below: `toast_history`, which has no key by default. The `toasts` command opens the list of this session's Toasts; set this key if you'd like a shortcut too.

See [Getting around](getting-around.md#toasts) for reading and dismissing Toasts.

### Heads up

- Whether Toasts are on belongs to this device. Both apps save it to `personal-ledger.conf` as `toasts`.

## Colour Theme and Colour Appearance

You choose how Personal Ledger looks from Settings, not from a configuration file. Two settings work together:

- **Colour Theme**: the set of colours the app draws in. Five are built in: Modernist (the default), High Contrast, Catppuccin, Gruvbox and Nord. Each one has a light and a dark version.
- **Colour Appearance**: which version you see. Light and Dark always use that version. System follows your computer's light or dark setting, and the picker tells you which one it found, for example "System (currently Dark)". If it can't find out, it uses Dark and says so: "System (not detected, using Dark)".

A change applies straight away, with no Apply button. Both belong to this device, like the date style, whichever Ledger is open or none, and they don't sync to your other devices. Both apps save them to `personal-ledger.conf` as `colour_theme` and `colour_appearance` (see the Personal Ledger Section).

### In the Desktop app

Open Settings and go to Display. Below the other display settings is a Colour Theme group:

- Appearance is a Light / Dark / System switch.
- Colour Theme is a grid of preview cards, each showing a small ledger drawn in that Colour Theme. The card you've chosen has a border in the accent colour and a bold name.
- With the keyboard, press `j` past the last setting to move onto the grid, use the arrow keys or `h` `j` `k` `l` to move between cards, and press `Enter` to choose one. Moving between cards doesn't change anything until you press `Enter`.
- To leave the grid, press `Esc` to go back up to the settings above it. `Tab` and `Shift+Tab` leave the grid and move to the next or previous part of the window, and `Ctrl+d` and `Ctrl+u` leave it and scroll the page. Other keys leave you on the grid.
- From the command palette you can also run `colour-theme modernist`, `colour-theme high-contrast`, `colour-theme catppuccin`, `colour-theme gruvbox` or `colour-theme nord`, and `colour-appearance light`, `colour-appearance dark` or `colour-appearance system`. Each opens Settings › Display, and with no value (or one it doesn't know) only that. `Tab` completes the value.

When your computer switches between light and dark, the Desktop follows it straight away if Appearance is System.

### In the TUI

Open Settings › Display (`settings display`), where you'll find the colour theme and appearance rows. Press `Enter` on a row to open a list. Each Colour Theme in the list shows seven colour swatches. As you move with `j` and `k`, the screen previews that choice; press `Enter` to keep it or `Esc` to go back to what you had.

The TUI draws the Colour Theme's exact colours by default. If your terminal only supports 256 colours, it uses the closest ones it has. If it only supports 16 colours, or you set `terminal_colours = true` (see the Personal Ledger Section), it uses your terminal's own colours instead. You can still change the rows while `terminal_colours` is on, and a note under them explains why this TUI isn't using them.

For System, the TUI asks your terminal whether its background is light or dark when it starts. It doesn't notice a change after that, so restart the TUI to pick up a new setting.

### Changing individual colours

If a built-in Colour Theme is nearly right, you can change individual colours on one device with the `[theme]` section below. While any colour is changed that way, Settings shows a note under the pickers naming the colours and the file they came from. If a colour you set is hard to read against another, Settings shows a warning line such as "accent on background is 2.4:1, needs 3:1".

### Heads up

- Your Colour Theme and Colour Appearance don't follow you to your other devices. On one computer the TUI and the Desktop app share them: a change in one is the other's the next time it starts.

## Theme Section

The `[theme]` section overrides the colours of the Colour Theme you picked in Settings, on this Client only. It holds only the seven Colour Role keys; it can't choose a Colour Theme or Colour Appearance, which are the `colour_theme` and `colour_appearance` keys of the Personal Ledger Section. Every other colour (borders, hover, selection, chart series) is calculated from these roles, so it follows your overrides. Changing `[theme]` needs a restart.

A key in `[theme]` applies to both the light and dark Colour Variants. A key in `[theme.light]` or `[theme.dark]` applies to that Colour Variant only and wins over the same key in `[theme]`. Name only the roles you want to change; the rest come from the Colour Theme.

Keys: `foreground`, `background`, `accent`, `cursor`, `muted`, `positive`, `negative`.

* Type: Hex colour, with or without the leading `#` (e.g. `"#1F6FEB"` or `"1F6FEB"`)
* Default: unset (the Colour Theme's own colour)
* Environment Variable: PERSONAL_LEDGER_THEME__ACCENT, PERSONAL_LEDGER_THEME__DARK__ACCENT (and so on for each key)

A value that isn't a hex colour, or a key that isn't one of the seven roles, is ignored with a warning in the log; the Client still starts. A colour that fails the contrast rules is still used, with a warning in the log and in Settings.

Example:

```ini
[Theme]
accent = "#1F6FEB"

[Theme.Dark]
accent = "#58A6FF"
```

### Making your own look

To give this Client its own look, override all seven Colour Roles. Set the same keys under `[Theme.Light]` and `[Theme.Dark]`, so each Colour Variant has its own colours:

```ini
[Theme.Light]
foreground = "#1F2328"
background = "#FFFFFF"
accent = "#1F6FEB"
cursor = "#1F6FEB"
muted = "#656D76"
positive = "#1A7F37"
negative = "#CF222E"

[Theme.Dark]
foreground = "#E6EDF3"
background = "#0D1117"
accent = "#58A6FF"
cursor = "#58A6FF"
muted = "#8B949E"
positive = "#3FB950"
negative = "#F85149"
```

Your overrides change the colours of the Colour Theme you picked, and the Colour Theme picker still lists the built-in themes. Overriding every role doesn't add a new Colour Theme, and the look stays on this Client.

## Keybindings Section

The `[Keybindings]` section defines the keyboard navigation keys and key combinations. Refer to [Navigation and keyboard grammar](navigation-design.md) for Personal Ledger's philosophy and approach to keyboard navigation.

The section has one fixed key, `super_key` — the modifier held down for global shortcuts, mirroring a window manager's mod/prefix key. It accepts `"ctrl"`, `"alt"`, `"shift"`, `"super"`, or `"none"` to require no modifier at all, and defaults to `"ctrl"`. Everything else in the section is an open-ended map of command name to key, so new screens can add their own commands without a schema change. Binding two commands to the same key is a startup error, since it would leave one of them unreachable.

The built-in defaults are:

| Command              | Default key |
| -------------------- | ----------- |
| `back`               | `esc`       |
| `help`               | `?`         |
| `open_command_popup` | `:`         |
| `move_up`            | `k`         |
| `move_down`          | `j`         |
| `select`             | `enter`     |
| `new`                | `n`         |
| `delete`             | `d`         |
| `confirm`            | `y`         |
| `cancel`             | `x`         |
| `toast_history`      | unbound     |

While a Dialog is open, its keys are the Dialog keymap, which takes `select` and `back` from the table above and adds these:

| Command           | Default key                                         |
| ----------------- | --------------------------------------------------- |
| `next_field`      | `tab`                                               |
| `previous_field`  | `shift+tab`                                         |
| `select_next`     | `down`, `ctrl+n`                                    |
| `select_previous` | `up`, `ctrl+p`                                      |
| `submit`          | `ctrl+enter`                                        |
| `list_next`       | `j`                                                 |
| `list_previous`   | `k`                                                 |
| `go_into`         | `l`                                                 |
| `go_up`           | `h`, `backspace`                                    |
| `paste`           | `ctrl+v`, `ctrl+shift+v`, `shift+insert`, `super+v` |
| `copy`            | `ctrl+c`, `ctrl+insert`, `super+c`                  |
| `cut`             | `ctrl+x`, `shift+delete`, `super+x`                 |
| `select_all`      | `ctrl+a`, `super+a`                                 |

`select` opens a closed list, picks from an open one, and otherwise confirms the Dialog once its form is valid; `submit` confirms a valid form from any field; `back` closes an open list first, otherwise cancels the Dialog. On the Desktop the module Dialogs read this keymap, and so does the Transactions filter popover; a Dialog not yet on a module keeps its fixed keys until it moves. Rebinding `select_next` or `select_previous` replaces both of its keys with the one you give. `list_next` and `list_previous` step a list only in a Dialog that is showing one right then (the Pay Dialog's Match list, and the Budgets Switcher, Manage, Detail, Fill and Stop Dialogs); in any other Dialog or field the key types, and those Dialogs' legends show the chords in effect. Rebind them to a key those Dialogs don't use for an action of their own: on `n`, say, the Budgets Switcher's New no longer opens. The popover has one command of its own, `transactions.reset_filters` (`F`, paired with `f` to open it), which puts its draft back to the defaults, and its status-line legend shows the chords in effect.

`go_into` and `go_up` are the folder picker's own steps (the Data folder picker, in both Clients): into the folder under the cursor, and up to its parent. In every other Dialog, field and the palette the keys type. Rebinding `go_up` replaces both of its keys with the one you give.

`paste`, `copy`, `cut` and `select_all` work in a Desktop text box that has focus; with none focused each key does what it did before. `super+` is the platform key, Cmd on macOS; on Omarchy, Super+V and its kin arrive as their Ctrl chords. Rebinding one of them replaces all of its keys with the one you give. A paste into a one-line box drops line breaks and tabs and trims spaces from both ends. Copy and cut with nothing selected do nothing, and while the Price source API key is hidden they leave the clipboard alone and say so on the status line. Every Desktop text box takes them. A focused text box also takes fixed keys, which can't be rebound: `left` and `right` move the caret, `home` and `end` go to the start and end, `shift` with any of them selects, `backspace` and `delete` delete behind and ahead, and `ctrl+left`, `ctrl+right`, `ctrl+backspace` and `ctrl+delete` move or delete a word (`alt` in place of `ctrl` on macOS), `shift` with the word moves selecting. In the multi-line import paths box, `up` and `down` move a line (`shift` selects by line), and `ctrl+home` and `ctrl+end` go to the start and end of the whole text (`cmd+up` and `cmd+down` on macOS). The `?` Help card lists them.

The Desktop's command palette reads the Dialog keymap too, though it isn't a Dialog: `select_next` and `select_previous` move the selection, `next_field` completes the selected command's name, `select` runs it and `back` closes the palette, and any other key types into it. It adds one command of its own, `history_back` (`ctrl+r`), which recalls the commands run before, newest first, and its footer shows the chords in effect.

On the Desktop, the keys that work on every screen are the global keymap, which takes `back`, `help`, `open_command_popup`, `move_up`, `move_down`, `select` and `toast_history` from the first table and adds these:

| Command              | Default key |
| -------------------- | ----------- |
| `sidebar_toggle`     | `b`         |
| `focus_next`         | `tab`       |
| `focus_previous`     | `shift+tab` |
| `insert`             | `a`         |
| `undo`               | `u`         |
| `redo`               | `ctrl+r`    |
| `move_first`         | `g g`       |
| `move_last`          | `G`         |
| `half_page_down`     | `ctrl+d`    |
| `half_page_up`       | `ctrl+u`    |
| `arrow_down`         | `down`      |
| `arrow_up`           | `up`        |
| `home`               | `home`      |
| `end`                | `end`       |
| `page_down`          | `pagedown`  |
| `page_up`            | `pageup`    |
| `jump_dashboard`     | `g d`       |
| `jump_transactions`  | `g t`       |
| `jump_documents`     | `g f`       |
| `jump_bills`         | `g w`       |
| `jump_budgets`       | `g b`       |
| `jump_settings`      | `g s`       |

Cash, Credit cards, Inventory, Investments, Loans, Notifications and Reports have no jump until their screens are built.

A key written with a space is a sequence: press `g`, let go, then the letter, within a second. The movement keys move whichever list or rail has focus, so an override of `move_down` or `home` moves the Units and Bills lists as well as the rails. `focus_next`, `insert`, the movement keys and `select` give way to a screen that uses the same key for something of its own, such as Bills' `tab`, which switches tab.

`quit` is deliberately **not** configurable: `ctrl+w` and the `:exit` command quit both apps, and neither reads this section.

`undo` and `redo` step back and forward through what you've changed, on every screen; with nothing to undo or redo they say so on the status line. A Dialog, the palette, a text field or the Transactions filter takes the key first, so there `u` types and `ctrl+r` does that surface's own thing (the Transactions filter resets on `F`).

`toast_history` has no default key because the `toasts` command opens the Toast history; set it to bind one. See [Toasts design](toasts-design.md).

Individual bindings can be overridden by environment variable with the `PERSONAL_LEDGER_KEYBINDINGS__` prefix, e.g. `PERSONAL_LEDGER_KEYBINDINGS__BACK=ctrl+h` or `PERSONAL_LEDGER_KEYBINDINGS__SUPER_KEY=alt`.

Note that the `g`-leader navigation grammar described in [navigation-design.md](navigation-design.md) (`g d` for the dashboard, `g b` for budgets, and so on) is the intended design, but neither Client reads its bindings from this section yet — `lib-config` parses and validates the section, and the bins still use their own hardcoded shortcuts.

Example:

```ini
[Keybindings]
super_key = "ctrl"
back = "esc"
help = "?"
open_command_popup = ":"
move_up = "k"
move_down = "j"
select = "enter"
new = "n"
delete = "d"
confirm = "y"
cancel = "x"
```

## Sync Server Section

bin-sync-server uses a reduced precedence chain instead (ADR-0014): Environment Variables → Explicit Configuration File (--config/-c) → Built-in Defaults. The Current Working Directory/Executable Directory/User/System tiers don’t apply – they don’t correspond to anything meaningful inside a Docker container, the Sync Server’s only deployment target.

The [Sync-Server] section currently has two settings:

bind_address

The socket address the Sync Server’s gRPC/HTTP listener binds to.

* Type: String
* Default: "0.0.0.0:50051"

database_uri

The URI of the Sync Server’s own database (its durable Change Set log, per ADR-0009) — not a Client’s local `[General] file`; the Sync Server’s database is server-side storage, unrelated to any Client’s local Ledger file. Connection-pool settings (max/min connections, timeouts) are fixed in code, not configurable. A relative path resolves against the Sync Server's working directory (`/data` in the Docker image), and a missing database file is created on start.

* Type: String
* Default: "sqlite:./sync-server.sqlite"

Example:

```ini
[Sync-Server]
bind_address = "0.0.0.0:50051"
database_uri = "sqlite:./sync-server.sqlite"
```

* Hardcoded default values in the application code

Higher precedence sources override lower precedence ones. For example, an environment variable will override any configuration file setting.

Example Configuration File

```ini
# Personal Ledger Configuration File
#
# This file contains configuration settings for the Personal Ledger.
# It uses INI format with sections and key-value pairs.
#
# Section names are case-insensitive, and `-` and `_` are interchangeable (e.g., [Sync-Server]
# or [sync_server] both work).
# Values should be quoted strings where appropriate.
#
# For more information, see the documentation at docs/settings.md



# Settings › General. The file itself is chosen only with --config.
[General]
# on_start = reopen
# start_view = dashboard
# toasts = true

# Optional: the interface Locale, as a BCP-47 tag -- "en-US", "en-GB" or "en-AU".
# When absent, the operating system's locale is used, falling back to "en-US".
# locale = "en-AU"

# Client data directory: the folder `:open` and `:new` start in. Give a full path, such as
# "/home/ian/Documents/Personal Ledger", or one relative to the folder the Client starts in, such
# as "./data". A leading `~` is not expanded: it is a shell shorthand, not something every
# operating system has, so "~/Documents" names a folder called `~` in the working directory.
# data = "/home/ian/Documents/Personal Ledger"

# Optional: a Ledger file to open at start, overriding on_start. Usually left unset, so the
# Client reopens the last Ledger, or none, as on_start says.
# file = "/home/ian/Documents/Personal Ledger/My-Personal-Ledger.pldb"


# Settings › Display. Each shows its default.
[Display]
# colour_theme = modernist
# colour_appearance = system
# date_style = default
# row_density = regular
# status_glyphs = unicode
# start_sidebar_minimised = false
# hint_bar = true
# terminal_colours = false


# Settings › Logs, read by all three binaries.
[Logs]
# log = "debug"

# Optional: also write log output to this file, in addition to the console
# log_file_path = "/var/log/personal-ledger/personal-ledger.log"



# Keyboard navigation keys and key combinations.
[Keybindings]

# super_key = "ctrl"
# back = "esc"
# help = "?"
# open_command_popup = ":"
# move_up = "k"
# move_down = "j"
# select = "enter"
# new = "n"
# delete = "d"
# confirm = "y"
# cancel = "x"

# Optional: override Colour Roles of the chosen Colour Theme on this Client.
# A bare [Theme] key applies to both Colour Variants; [Theme.Light] and [Theme.Dark]
# apply to one and win over the bare key. Name only the roles you want to change.
# [Theme]
# foreground = "#1F2328"
# background = "#FFFFFF"
# accent = "#1F6FEB"
# cursor = "#1F6FEB"
# muted = "#656D76"
# positive = "#1A7F37"
# negative = "#CF222E"
# [Theme.Light]
# foreground = "#1F2328"
# background = "#FFFFFF"
# accent = "#1F6FEB"
# cursor = "#1F6FEB"
# muted = "#656D76"
# positive = "#1A7F37"
# negative = "#CF222E"
# [Theme.Dark]
# foreground = "#E6EDF3"
# background = "#0D1117"
# accent = "#58A6FF"
# cursor = "#58A6FF"
# muted = "#8B949E"
# positive = "#3FB950"
# negative = "#F85149"

# Only read by bin-sync-server -- bin-tui/bin-desktop ignore this section.
[Sync-Server]
bind_address = "0.0.0.0:50051"
database_uri = "sqlite:./sync-server.sqlite"
```

This example is kept in sync with the file shipped at `config/personal-ledger.conf`.


References

Per ADR-0014, Configuration covers only settings needed before the app (or its database) can run: the database location (a Client’s optional `[General] file` override, or the Sync Server’s own `[Sync-Server] database_uri`) and the telemetry level; connection-pool tuning (max/min connections, timeouts) is fixed in code rather than configurable. The gRPC bind address is Sync-Server-only. Everything else the user might tweak from inside a running Client — colour theme, date format, default Unit — is a Preference instead, stored in the Ledger: today the base Unit. A device's settings are the exception (ADR-0053): Toasts, the Colour Theme and Appearance, the date style, On start and Start view belong to the device rather than the Ledger, so they are Configuration in the `[General]` and `[Display]` sections (ADR-0057), which Settings writes. Both apps read them from here.

lib-config is shared by all three consumers (bin-tui, bin-desktop, bin-sync-server), but they don’t all see the same sections or search the same locations — see Configuration Hierarchy and Sync Server Section below.

## For developers

Curious how settings are structured in the codebase, or planning to change them? See the [Settings development documentation](development/settings.md).
