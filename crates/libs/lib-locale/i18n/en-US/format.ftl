## Formatting Messages: where a Unit's code sits beside a quantity that is not a fiat amount.

unit-quantity = { $quantity } { $code }

## Words accepted in a typed date, besides the Locale's numeric form and ISO. English is always
## accepted as well, so a missing translation cannot stop `today` working.

date-word-today = today
date-word-yesterday = yesterday
date-word-tomorrow = tomorrow

## The part of a date a validation error points at.

date-field-day = day
date-field-month = month
date-field-year = year

## Typed date validation. `$example` is today's date in the Locale's field order with a four-digit year, `$iso` today's
## ISO date and `$words` the accepted words.

date-error-empty = Enter a date.
date-error-unrecognised = Enter a date like { $example } or { $iso }, or a word such as { $words }.
date-error-unrecognised-iso = Enter a date like { $iso }, or a word such as { $words }.
date-error-out-of-range = That is not a valid { $field } for a date.
date-error-bad-year = Use a four-digit year.
date-error-year-required = Include the year.

## Key hints. `$key` and `$action` are passed as tokens, so the caller can style the key.

# @rich
hint-press-key = Press { $key } to { $action }

## How long ago something happened, in the largest whole unit (`lib_locale::format::ago`): when a
## History entry was recorded, a file modified, a price source last fetched. `$value` is a count
## of the unit named.

ago-just-now = just now
ago-minutes = { $value ->
    [one] { $value } minute ago
   *[other] { $value } minutes ago
}
ago-hours = { $value ->
    [one] { $value } hour ago
   *[other] { $value } hours ago
}
ago-days = { $value ->
    [one] { $value } day ago
   *[other] { $value } days ago
}
ago-weeks = { $value ->
    [one] { $value } week ago
   *[other] { $value } weeks ago
}
ago-months = { $value ->
    [one] { $value } month ago
   *[other] { $value } months ago
}
ago-years = { $value ->
    [one] { $value } year ago
   *[other] { $value } years ago
}
