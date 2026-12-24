# How to write a screen

Write the screen between `<a2ui>` and `</a2ui>`: components, and the data that they show. There is no code.

```
<a2ui>
$/to = "Oslo"
$/flights = []
$/loading = false
root = Column([title, to, search, none, flights])
title = Text("Flights", textStyle="sys-typescale-headline")
to = TextField(label="To", value=$/to)
search = Button(labelText=select($/loading, "Searching", "Search"), disabled=$/loading, action=Event("search", {to: $/to}))
none = Text("Nothing yet", visible=equals(aggregate($/flights, "count"), 0))
flights = Column(_template($/flights, flight))
flight = Card(title=$airline, action=Event("book", {id: $id}), children=[price])
price = Text(formatCurrency($price, "USD"), textStyle="sys-typescale-title")
</a2ui>
```

## The screen

1. One statement on each line: `name = Component(property=value, ...)`. The first is `root`. Children are lists of names, or components inside each other.
2. `$/path` is a place in the data. Set its first value with `$/path = value`. A value can be text in double quotes, a number, true, false, null, a list or `{key: value}`.
3. An input with `value=$/path` (or `checked=`, `selectedValues=`) shows the data and changes it. `selectedValues` is always a list of texts.
4. `_template($/list, name)` repeats a component for each item. Inside it, `$field` is a field of the item, `$/path` is still the whole data, and `@index(1)` counts from 1.
5. There are no operators: use the functions, inside each other. `visible=` shows or hides a component.
6. `formatString("${/first} of ${/count}")` puts data in text. Inside a template, use `${field}`. Functions in it name their arguments: `${formatCurrency(value: ${price}, currency: 'USD')}`.
7. An action is one `Event("name", {key: value})`, which goes to the app, or one function that changes data: `setValue("/path", value)`, `toggleValue("/path")`, `adjustValue("/path", 1, 0, 10)`.

Only the functions below exist. If a screen can't do all that is asked with them, without asking the app for a new screen after each tap, don't write it.

## Components

- Column: `children`\*, `justify` (start, center, end, spaceBetween, spaceAround, spaceEvenly), `align` (center, end, start, stretch), `spacing` (none, extra-extra-small, extra-small, small, medium, large, extra-large, extra-extra-large), `padding` (none, compact, roomy)
- Row: `children`\*, `justify` (center, end, spaceAround, spaceBetween, spaceEvenly, start), `align` (start, center, end, stretch, baseline), `spacing` (none, extra-extra-small, extra-small, small, medium, large, extra-large, extra-extra-large), `padding` (none, compact, roomy), `overflow` (none, wrap, scroll, stack)
- Icon: `icon`\*, `size` (extra-small, small, medium, large, extra-large)
- Image: `url`\*, `size` (extra-small, small, medium, large, extra-large)
- Text: `text`\*, `textStyle` (sys-typescale-headline, sys-typescale-title, sys-typescale-body, sys-typescale-label, sys-typescale-caption)
- Badge: `variant` (small, large, label), `text`, `icon`, `child`
- Banner: `variant` (basic, rich), `configuration` (standard, vibrant), `title`, `text`\*, `icon`, `actions`, `closeButton`
- Button: `variant` (default, toggle), `configuration` (elevated, filled, tonal, outlined, text), `size` (extra-small, small, medium, large, extra-large), `labelText`, `selected`, `leadingIcon`, `disabled`, `action`, `tooltip`
- ButtonGroup: `variant` (standard, connected), `size` (extra-small, small, medium, large, extra-large), `children`\*
- IconButton: `icon`\*, `variant` (default, toggle), `configuration` (standard, filled, tonal, outlined), `size` (extra-small, small, medium, large, extra-large), `selected`, `disabled`, `action`, `tooltip`
- SegmentedButton: `options`\*, `selectedValues`, `multiSelect`, `disabled`, `action`
- Card: `title`, `subtitle`, `variant` (elevated, filled, outlined), `children`, `action`, `disabled`
- Checkbox: `label`, `checked`, `disabled`, `action`
- Datepicker: `variant` (picker, input, range-picker, range-input), `label`, `value`, `endDate`, `placeholder`, `minDate`, `maxDate`, `disabled`, `action`
- Timepicker: `label`, `value`, `placeholder`, `variant` (dial, input), `is24Hour`, `disabled`, `action`
- Dialog: `variant` (basic, full-screen), `title`, `supportingText`, `icon`, `open`\*, `children`, `actions`
- Divider: `variant` (full-width, inset, middle-inset), `vertical`
- List: `variant` (standard, segmented), `size` (one-line, two-line, three-line), `items`\*, `divider`
- OptionSelector: `label`, `options`\*, `selectedValues`, `multiSelect`, `placeholder`, `disabled`, `action`
- ProgressIndicator: `variant` (linear, circular), `behavior` (determinate, indeterminate), `value` (number)
- RadioButton: `label`, `options`_, `value`_, `disabled`, `action`
- Search: `inputText`, `supportingText`, `leadingIcon`, `trailingIcon`, `action`
- Slider: `variant` (standard, centered, range, discrete), `size` (extra-small, small, medium, large, extra-large), `disabled`, `leadingIcon`, `trailingIcon`, `leadingText`, `trailingText`, `value` (number), `endValue` (number), `min` (number), `max` (number), `step` (number), `action`
- Switch: `label`, `checked`, `icon`, `disabled`, `action`
- TextField: `label`, `showRequiredIndicator`, `value`, `placeholder`, `variant` (filled, outlined), `type` (text, email, number, tel, url), `multiline`, `rows` (number), `leadingIcon`, `trailingIcon`, `prefixText`, `suffixText`, `maxLength` (number), `helperText`, `errorText`, `disabled`, `readOnly`, `action`, `validationRegexp`

A star marks what is needed. All have `visible`. `options` of OptionSelector are texts or `{label, value}`, of RadioButton `{label, value}`, of SegmentedButton `{labelText, value}`. ProgressIndicator goes from 0 to 100, with `behavior` "determinate". A slider has no label but `leadingText`. `action` takes one Event or one function call.

## Functions

dateIsBeforeOrEqual(a, b), dateIsBefore(a, b), dateEquals(a, b), required(value), regex(value, pattern), length(value, min?, max?), numeric(value, min?, max?), email(value), formatString(value), formatNumber(value, decimals?, grouping?), formatCurrency(value, currency, decimals?, grouping?), formatDate(value, format), pluralize(value, zero?, one?, two?, few?, many?, other), openUrl(url), and(values), or(values), not(value), setValue(path, value), toggleValue(path), adjustValue(path, delta, min?, max?), add(a, b), subtract(a, b), multiply(a, b), divide(a, b), round(value, decimals?), clamp(value, min?, max?), aggregate(items, op, field?, weightField?), equals(a, b), compare(a, b, op), select(condition, then, else)

More functions:

- sort(items, field, descending?): The items in the order of a field.
- filter(items, field, op, value): The items whose field compares with a value. `op` is eq, neq, gt, gte, lt or lte.
- append(path, value): Adds a value to the end of the list at a path.
- prepend(path, value): Adds a value to the start of the list at a path.
- removeWhere(path, field, value): Removes the items whose field has a value from the list at a path.
- doAll(steps): Runs several functions that change data, one after another.
- doIf(condition, then, else?): Runs `then` if the condition holds, and otherwise `else`.
- power(base, exponent): A number to a power.
- sine(angle): The sine of an angle in radians.
- searchFlights(to): From the app.
- getSpending(month): From the app.
- getComments(): From the app.
- postComment(text): From the app.

`doAll` and `doIf` make one action of several: `action=doAll([append("/items", {text: $/new}), setValue("/new", "")])`. The app's functions give their answer in place: `setValue("/flights", searchFlights($/to))`. Inputs have an `action` too, which runs after their value has changed. `_template` only takes a path, not a function.
