## The Prices module's Messages, read by its Presenters: the Price Sources table, its Dialogs and
## fetching. Each Client composes this layer into its Locale; no Client catalogue keeps a copy.

prices-hint-price-source = price source
prices-hint-test = test
prices-hint-units = units
prices-activity-source-saved = Saved price source { $name }
prices-activity-source-deleted = Deleted price source { $name }
prices-changed-source-added = Add price source { $name }
prices-changed-source-edited = Edit price source { $name }
prices-changed-source-deleted = Delete price source { $name }
prices-pane-source-meta = { $origin } · prices { $kinds } · { $key }
prices-pane-origin-built-in = built-in
prices-pane-origin-custom = custom
prices-pane-every-kind = every kind
prices-pane-key-needed = key needed
prices-pane-key-not-needed = key not needed
prices-pane-key-optional = key optional
prices-pane-api-key = API key
prices-pane-api-key-saved = Saved
prices-pane-api-key-not-set = Not set
prices-pane-powered-by-coingecko = Powered by CoinGecko
prices-pane-yahoo-unofficial = Yahoo Finance's API is unofficial and may stop working.
prices-pane-source-custom = { $name } · custom
prices-pane-values = Values
prices-pane-values-none = No units use this source.
prices-pane-values-no-ledger = No Ledger open: VALUES shows an open Ledger's units.
prices-pane-symbol = symbol
prices-pane-symbol-value = { $label } { $symbol }
prices-pane-quoted-in = quoted in { $code }
prices-pane-values-note = Each unit sets its own symbol in Edit unit.
prices-pane-values-note-custom = Each unit sets its own symbol in Edit unit. Deleting this source leaves these units reading Not on this device.
prices-toast-price-fetched = Fetched { $code } at { $price }
prices-toast-source-saved = Saved price source { $name }
prices-toast-source-deleted = Deleted price source { $name }{ $moved ->
    [0] {""}
    [one] {" · "}{ $moved } unit now reads Not on this device
   *[other] {" · "}{ $moved } units now read Not on this device
}
prices-refusal-source-overridden = { $path } sets this price source, so it isn't changed here.
prices-refusal-sources-file-refused = This device's personal-ledger.conf was refused, so nothing was saved: see its fix on the Units page.
prices-refusal-no-sources-file = This device has no configuration folder to keep price sources in.
prices-refusal-sources-not-written = Nothing was saved: this device's personal-ledger.conf couldn't be written.
prices-sources-refused-not-restricted = Price sources in { $path } weren't read: others can reach it. Fix: { $fix }
prices-sources-refused-garbled = Price sources in { $path } weren't read: line { $line } can't be read.
prices-sources-refused-unreadable = Price sources in { $path } weren't read: the file can't be read.
prices-source-overridden = set by { $path }
prices-refusal-built-in-endpoint = A built-in price source's address isn't edited here.
prices-refusal-built-in-delete = A built-in price source can't be deleted.
prices-refusal-source-name-taken = Another price source on this device is already named that.
prices-refusal-source-name-built-in = A custom price source can't take a built-in source's name.
prices-refusal-source-name-fixed = A custom price source's name can't change: delete it and add it again to rename it.
prices-refusal-request-part-filled = Fill in { $field }, or empty every request field to price this source's units by hand.
prices-price-source-add =
    .title = Add price source
    .submit = Add price source
prices-price-source-edit =
    .title = Edit price source — { $name }
    .submit = Save
prices-price-source-delete =
    .title = Delete price source — { $name }
    .submit = Delete price source
prices-price-source-field-address = Address
prices-price-source-field-request = Request
prices-price-source-field-price-path = Price path
prices-price-source-field-auth = Authentication
prices-price-source-field-key-param = Key parameter
prices-price-source-field-headers = Headers
prices-price-source-field-api-key = API key
prices-price-source-name-placeholder = e.g. Alpha Vantage
prices-price-source-address-placeholder = https://
prices-price-source-request-placeholder = /query?symbol={ "{" }symbol{ "}" }
prices-price-source-price-path-placeholder = /price
prices-price-source-key-param-placeholder = apikey
prices-price-source-headers-placeholder = Accept: application/json
prices-price-source-name-help = Shown in the Price Sources table and the unit picker.
prices-price-source-field-note = Note
prices-price-source-note-placeholder = e.g. https://
prices-price-source-note-help = Optional. Where you look this source's prices up, as text or a link.
prices-price-source-request-help = { "{" }symbol{ "}" } is the unit's symbol and { "{" }quote{ "}" } the unit it's quoted in; { "{" }symbol_lower{ "}" } and { "{" }quote_lower{ "}" } are the same in lower case.
prices-price-source-headers-help = Optional. Name: value, with | between headers. Sent with every request and shown in the clear, so never put a key here.
prices-price-source-price-path-help = A JSON pointer to the price in the response.
prices-price-source-key-note = Saved in this device's personal-ledger.conf, which only you can read. It never travels with the Ledger.
prices-price-source-key-optional-note = Optional. Without a key { $name } is asked keyless, at a lower call limit.
prices-price-source-coingecko-key-steps = To get a free Demo key, sign up at CoinGecko, open the Developer Dashboard, choose + Add New Key and paste the key here.
prices-price-source-coingecko-key-link = Open CoinGecko's Developer Dashboard
prices-price-source-key-saved-placeholder = Key saved · leave blank to keep it
prices-price-source-key-hidden-copy = The API key is hidden: show it to copy or cut.
prices-price-source-remove-key = Remove key
prices-price-source-show-key = Show API key
prices-price-source-hide-key = Hide API key
prices-price-source-hint-show-key = show key
prices-price-source-hint-hide-key = hide key
prices-price-source-auth-none = None
prices-price-source-auth-api-key = API key
prices-price-source-test = Test
prices-price-source-built-in = { $name } · built-in
prices-price-source-built-in-help = Built-in sources update with the app, so their address isn't edited here.
prices-price-source-usage = { $count ->
    [0] No units use this source.
    [one] Values { $count } unit: { $codes }.
   *[other] Values { $count } units: { $codes }.
}
prices-price-source-delete-warning = This price source values { $count ->
    [one] { $count } unit
   *[other] { $count } units
}.
prices-price-source-delete-fallback = { $count ->
    [one] { $count } unit in the open ledger will read Not on this device and keeps its last price: { $codes }.
   *[other] { $count } units in the open ledger will read Not on this device and keep their last prices: { $codes }.
}
prices-price-source-delete-no-ledger = Units linked to it in any Ledger will read Not on this device until you add it again.
prices-price-source-delete-confirm-label = Type { $name } to confirm
prices-fetch-failure-offline = Offline
prices-fetch-failure-rate-limited = Rate limited
prices-fetch-failure-key-missing = Key missing
prices-fetch-failure-key-rejected = Key rejected
prices-fetch-failure-source-error = Source error
prices-fetch-failure-not-found = Not found
prices-fetch-failure-no-price = No price
prices-fetch-detail-offline = couldn't reach { $source }
prices-fetch-detail-rate-limited = { $source } asked to be called less often
prices-fetch-detail-key-missing = { $source } needs an API key this device doesn't have
prices-fetch-detail-key-rejected = { $source } refused the API key
prices-fetch-detail-source-error = { $source } answered with an error
prices-fetch-detail-not-found = { $source } has no { $symbol } in { $quote }
prices-fetch-detail-no-price = { $source } gave no price for { $symbol } in { $quote }
prices-fetch-round-offline = offline, try again later
prices-fetch-round-rate-limited = rate limited, try again later
prices-fetch-round-key-missing = no API key on this device
prices-fetch-round-key-rejected = the API key was refused
prices-fetch-round-source-error = it answered with an error
prices-toast-fetch-round-failed = Couldn't fetch from { $source }: { $reason }
prices-toast-fetch-unit-failed = Couldn't fetch { $code }: { $detail }
prices-toast-fetch-some-failed = Fetched { $fetched ->
    [one] { $fetched } price
   *[other] { $fetched } prices
} from { $source }; { $failed } { $what }
prices-toast-fetch-round-stopped = Fetched { $fetched ->
    [one] { $fetched } price
   *[other] { $fetched } prices
} from { $source }; then { $reason }
prices-fetch-some-not-found = not found
prices-fetch-some-no-price = with no price
prices-fetch-some-failed = failed
prices-toast-fetching = Fetching prices from { $source }…
prices-toast-already-fetching = Already fetching prices from { $source }
prices-status-fetch-no-units = No active Unit uses { $source }
# A call a person asked for beginning to wait out the source's `Retry-After`: `$seconds` as it
# begins, never counted down.
prices-toast-fetch-waiting = Waiting for { $source }, { $seconds } s…
prices-toast-fetch-round-fetched = Fetched { $fetched ->
    [one] { $fetched } price
   *[other] { $fetched } prices
} from { $source }
prices-price-source-field-symbol = Symbol
prices-price-source-symbol-placeholder = e.g. VAS.AX
prices-price-source-test-quoted = Quoted in { $quote }, the base unit.
prices-price-source-test-quoted-locale = Quoted in { $quote }, your locale's currency, with no ledger open.
prices-price-source-test-needs-field = Fill in { $field } to test.
prices-price-source-test-fix-field = Fix { $field } to test.
prices-price-source-test-needs-symbol = Type a symbol to test.
prices-price-source-test-needs-key = Type an API key to test.
prices-price-source-testing = Testing…
prices-price-source-test-found = Price found · { $ms } ms
prices-price-source-test-found-detail = { $symbol } · { $price } · tested { $time }
prices-price-source-test-unsaved = with unsaved changes
prices-price-source-test-response = Response · HTTP { $status }
prices-price-source-test-writes-nothing = A test writes nothing.
prices-price-source-history-heading = History
prices-price-source-field-history-request = History request
prices-price-source-field-series-shape = Series
prices-price-source-field-series-path = Series path
prices-price-source-field-date-path = Date path
prices-price-source-field-history-price-path = Close path
prices-price-source-history-request-placeholder = /history?symbol={ "{" }symbol{ "}" }&from={ "{" }from{ "}" }&to={ "{" }to{ "}" }
prices-price-source-series-path-placeholder = /prices
prices-price-source-date-path-placeholder = /date
prices-price-source-history-price-path-placeholder = /close
prices-price-source-history-help = Optional. Lets this source's units fill their past weeks. { "{" }from{ "}" } and { "{" }to{ "}" } are ISO dates, { "{" }from_unix{ "}" } and { "{" }to_unix{ "}" } Unix seconds, beside the request's placeholders.
prices-price-source-series-points = List of points
prices-price-source-series-keyed = Keyed by date
prices-price-source-series-path-help = A JSON pointer to the series in the response; blank for the whole response.
prices-price-source-point-paths-help = JSON pointers within each point. A date is an ISO date or datetime, or Unix seconds or milliseconds. Blank date path on a series keyed by date reads the key.
prices-price-source-test-history-found = History · { $count ->
    [one] { $count } point
   *[other] { $count } points
} · newest { $date } · { $close }
prices-price-source-test-history-failed = History · { $reason } · { $detail }
prices-price-source-test-history-response = History response · HTTP { $status }
prices-toast-test-found = { $source } works: { $symbol } · { $price } · { $ms } ms
prices-toast-test-failed = { $source } test: { $reason } · { $detail }
prices-toast-already-testing = Already testing { $source }
# A fetch failure's reason, as a Unit's Last fetch shows it: its name, then its detail.
prices-fetch-reason = { $name }: { $detail }
# Settings › Price Sources (#1858), a This device page.
prices-page-heading-note = this device · { $count ->
    [one] { $count } price source
   *[other] { $count } price sources
}
prices-column-values = Values
# SOURCE on a Custom source with no request, whose Units are priced by hand.
prices-source-by-hand = —
prices-page-note = Price sources and their API keys belong to this device, so every Ledger you open shares them. VALUES lists an open Ledger's units on each source; a unit picks its source in Edit unit on Units. Built-in sources can be renamed and retimed but not deleted. A unit with no source is priced by hand in Set price on Units.
prices-activity-testing = Testing { $source } on { $symbol }
prices-activity-fetching = Fetching { $source } into { $file }
prices-status-fetch-needs-ledger = Fetch now needs an open Ledger: :open or :new first
prices-command-new = add a Price Source
prices-command-edit = edit the selected Price Source
prices-command-delete = delete the selected Custom Price Source
prices-command-test = test the selected Price Source
prices-command-fetch = fetch the price of every Unit on the selected Price Source now
