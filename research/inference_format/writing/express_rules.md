# How to write a screen

Write the screen between `<a2ui>` and `</a2ui>`: components, and the data that they show. Only if the screen needs logic that components and functions can't do, add a `<script>` after it.

```
<a2ui>
$/to = "Oslo"
$/flights = []
$/loading = false
root = Column([title, to, search, none, flights])
title = Text("Flights", textStyle="sys-typescale-headline")
to = TextField(label="To", value=$/to)
search = Button(labelText=select($/loading, "Searching", "Search"), disabled=$/loading, action=Event("search"))
none = Text("Nothing yet", visible=equals(aggregate($/flights, "count"), 0))
flights = Column(_template($/flights, flight))
flight = Card(title=$airline, action=Event("book", {id: $id}), children=[price])
price = Text(formatCurrency($price, "USD"), textStyle="sys-typescale-title")
</a2ui>
<script>
async function search(data) {
  data.loading = true
  data.flights = await tools.searchFlights({to: data.to})
  data.flights.sort((a, b) => a.price - b.price)
  data.loading = false
}
</script>
```

## The screen

1. One statement on each line: `name = Component(property=value, ...)`. The first is `root`. Children are lists of names, or components inside each other.
2. `$/path` is a place in the data. Set its first value with `$/path = value`. A value can be text in double quotes, a number, true, false, null, a list or `{key: value}`.
3. An input with `value=$/path` (or `checked=`, `selectedValues=`) shows the data and changes it. `selectedValues` is always a list of texts.
4. `_template($/list, name)` repeats a component for each item. Inside it, `$field` is a field of the item, `$/path` is still the whole data, and `@index(1)` counts from 1.
5. There are no operators: use the functions, inside each other. `visible=` shows or hides a component.
6. `formatString("${/first} of ${/count}")` puts data in text. Inside a template, use `${field}`. Functions in it name their arguments: `${formatCurrency(value: ${price}, currency: 'USD')}`.
7. An action is one `Event("name", {key: value})`, which goes to the app, or one function that changes data: `setValue("/path", value)`, `toggleValue("/path")`, `adjustValue("/path", 1, 0, 10)`.

## The script

Only if it is needed, for example to sort, filter, add to a list, do several steps, wait, or calculate what the functions can't.

1. For `Event("name", {...})`, the function `name(data, context)` runs instead of the app. Change `data` in it, and the screen follows. `data.to` is `$/to`. It is always an object: keep every change in it.
2. `derive(data)` runs at the start and after every change, also of an input. Put in it what follows from other data.
3. `open(data)` runs once at the start.
4. `await tools.name({...})` asks the app for something. `send("name", {...})` tells the app that the person chose something. An event without a function goes to the app by itself.
5. It is plain JavaScript, with `setTimeout` and `setInterval`. After a timer, call `update()` to show what changed. There is no DOM, no network, and nothing to import.
6. Numbers in the data stay numbers. Format them in the screen.

## Components

{{components}}

## Functions

{{functions}}
