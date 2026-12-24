# How to write a screen in Craft

A screen is a template, `NAME.craft`, and, only if it needs logic that Craft can't express, `NAME.js`. Text goes in `children` of `Text`, `Badge` and `Button`.

```craft
import core;
import js;

widget Flight = Card(title: args.flight.airline, onClick: event "book" {id: args.flight.id}, children: [
  Text(children: js::currency(a: args.flight.price), bold: true),
]);

widget root { to: "Oslo" } = Column(gap: 12, children: [
  Text(children: concat(a: "Flights to ", b: state.to), size: "title"),
  TextField(label: "To", value: state.to, onChange: set state.to = event.value),
  Button(children: "Search", onClick: event "run" {do: "search", to: state.to}),
  ...for f in data.flights: Flight(flight: f),
]);
```

```js
// NAME.js. The template sends event "run" {...}, and shows what is in data.
export async function handle({event, state}, host) {
  // The first call has event.name "start". Then event.name is "run", with event.arguments.
  let flights = state.flights ?? [];
  if (event.arguments.do === 'search') {
    await host.__show({data: {flights, loading: true}}); // shows this before the wait
    flights = await host.searchFlights({to: event.arguments.to}); // asks the app for something
  }
  // state comes back in the next call. data is what the template reads. sent tells the app something.
  return {state: {flights}, data: {flights, loading: false}, sent: []};
}
```

Events with any other name than "run" go to the app: `event "book" {id: 3}`. The JavaScript can send them too: `sent: [{name: "book", data: {id: 3}}]`. The template named `root` is shown. Declare state with initial values.

## Components

- `Column`, `Row`: `gap`, `padding`, `align` (start, center, end), `grow`. Row also has `justify` (start, center, end, between) and `wrap`.
- `Card`: `title`, `subtitle`, `onClick`, and what Column has.
- `Text`: `size` (title, heading, body, caption), `bold`, `strike`, `color`, `grow`. `Badge`: `color`.
- `Button`: `onClick`, `kind` (primary, secondary, plain, danger), `disabled`.
- `TextField`: `label`, `value`, `onChange`, `onSubmit`, `placeholder`, `type` (text, number, email, password, date, time), `multiline`, `error`, `disabled`.
- `Checkbox`, `Switch`: `label`, `checked`, `onChange`, `disabled`.
- `Slider`: `label`, `value`, `min`, `max`, `step`, `onChange`.
- `Select`, `Tabs`: `value`, `options` (texts, or `{value, label}`), `onChange`. Select also has `label`.
- `Image`: `url`, `alt`, `height`. `Icon`: `name`, `size`, `color`. `Progress`: `value` from 0 to 1, `label`.
- `BarChart`: `data` (a list of `{label, value}`), `height`. `Divider`.

Properties are named arguments, as in `Row(gap: 8, justify: "between", children: [...])`.

## Functions

Standard, all with named arguments: `add`, `subtract`, `multiply`, `divide`, `mod`, `min`, `max`, `equals`, `notEquals`, `greaterThan`, `lessThan`, `greaterThanOrEqual`, `lessThanOrEqual`, `and`, `or`, `contains`, `concat` take `a` and `b`. `not`, `round`, `floor`, `ceil`, `abs`, `length`, `trim`, `isSet` take `value`. `orElse(value:, otherwise:)`, `listWith(list:, value:)`, `listWithout(list:, value:)`, `regex(value:, pattern:)`.

Formats, from `import js;`: `js::currency(a: 12.5, b: "USD")`, `js::number(a: 1234.5, b: 1)`, `js::percent(a: 0.25)`, `js::date(a: "2026-12-24", b: "medium")` (medium, short, weekday, time), `js::plural(a: 3, b: "flight")`.

# The language in detail

Its examples use other components. Use the ones above.

## Declarations

`widget Name = <root>;` declares a template. The root is a widget call, a
`switch` that gives one, or a `let` (below). A template may have **initial
state**, a map between its name and `=`:

```craft
import core;

widget Hello = Text(text: "Hello");

widget Counter { count: 0, open: false } = Button(
  child: Text(text: concat(a: "Clicked ", b: state.count)),
  onPressed: set state.count = add(a: state.count, b: 1),
);
```

A template reads what it is given through references:

| Reference         | Reads                                                                                                  |
| ----------------- | ------------------------------------------------------------------------------------------------------ |
| `args.name.parts` | the arguments of the call; for a component, the agent's properties                                     |
| `state.key.parts` | this template's local state                                                                            |
| `data.parts`      | the runtime's data; absent for A2UI components, which see only their properties                        |
| `media.property`  | the surface the template renders on ([Media](#media))                                                  |
| `event.parts`     | the arguments of the event that fires a handler, only inside a handler ([Handlers](#handlers))         |
| `item.parts`      | the item of an enclosing `...for item in ...`, or the argument of an enclosing builder `(item) => ...` |

A part is a name (a key of a map), a string (`args."first name"`) or an
integer (an index of a list): `args.flights.0.from.code`. Reading something
that isn't there gives `absent`, never an error.

## Values

| Value   | Example                              | Result                               |
| ------- | ------------------------------------ | ------------------------------------ |
| integer | `-3`                                 | `-3`                                 |
|         | `0xFF`                               | `255`                                |
| double  | `1.5`                                | `1.5`                                |
|         | `2e3`                                | `2000.0`                             |
| string  | `"caf\u00E9"`                        | `'café'`                             |
| boolean | `true`                               | `true`                               |
| list    | `[1, "two", [3]]`                    | `[1, "two", [3]]`                    |
| map     | `{label: "Gold", "price (USD)": 12}` | `{label: "Gold", "price (USD)": 12}` |
| absent  | `absent`                             | `absent`                             |

Strings take double or single quotes and backslash escapes such as `\n`,
`\"` and `\u00E9`.

Integers and doubles stay distinct (`2` is not `2.0`), but compare equal by
value. **Absent** stands for a missing value: an argument that wasn't passed,
a key that a map doesn't have, a function that has no answer
(`toInt(value: "ten")`). A building block treats an absent argument as not
given, so `color: absent` takes the default color, and a control whose
handler is absent is disabled. `null` isn't a value: a map entry written
`key: null` is dropped.

## Widget calls

`Name(arg: value, ...)` calls a building block or a template. A template's
arguments are evaluated only when it reads them, in the scope of the call.
Building blocks ignore arguments they don't take, and a template sees an
argument it isn't given as absent: a misspelled argument is not an error, so
test your templates (see the example's `templates_test.dart`).

A **widget builder**, `(item) => Widget(...)`, is a widget made later for a
value: `LazyList` builds one for each item in view. Read the builder's
argument with parts (`item.title`); a bare `item` doesn't parse:

```craft rejected
import core;

widget Names = LazyList(items: args.names, builder: (name) => Text(text: name));
```

```craft
import core;

widget Inbox = LazyList(height: 320, items: args.mails, builder: (mail) => Column(children: [
  Text(text: mail.subject, weight: "semibold"),
  Text(text: mail.from, variant: "caption"),
]));
```

The building blocks, their arguments, value formats, sizes and events are in
the [building blocks blueprint](../blueprints/features/craft_building_blocks.blueprint.md).
Two things to know: sizes are logical pixels, `"fill"` or `"hug"`; and a
field's `label` (`TextInput`, `Select`, `DatePicker`) is shown above it and
names it for assistive technology. `Select` options are strings or
`{label, value}` pairs: the user sees the label, the template gets the value.

## switch

`switch input { key: value, ..., default: value }` picks the value of the
first key equal to the input (with the equality of `equals`), else the
`default`, else absent. Only the chosen value is evaluated.

```craft
import core;

widget StatusPill = Box(
  padding: [2, 8],
  cornerRadius: 12,
  color: switch args.status { "onTime": "#FF137333", "delayed": "#FFB06000", default: "#FF5F6368" },
  child: Text(text: switch args.status { "onTime": "On time", "delayed": "Delayed", default: "Unknown" }, color: "#FFFFFFFF"),
);

widget Message = switch args.error {
  absent: Text(text: "All good"),
  default: Text(text: args.error, color: "#FFB3261E"),
};
```

There is no `if` expression: write `switch cond { true: a, default: b }`.

## Lists: `...for` and `...if`

Inside a list, `...for item in list: element` adds one element per item, and
`...if condition: element` adds the element only when the condition is
`true`. They nest, which filters a list:

```craft
import core;

widget Itinerary = Column(gap: 4, children: [
  Text(text: args.title, variant: "title"),
  ...for leg in args.legs: Text(text: concat(a: leg.from, b: concat(a: " to ", b: leg.to))),
  ...if isSet(value: args.note): Text(text: args.note, variant: "caption"),
  ...for seat in args.seats: ...if seat.free: Text(text: seat.number),
]);
```

There is no `else`: add a second `...if` with the opposite condition. A
`...for` over something that isn't a list adds nothing. These work in every
list, not only lists of widgets: `[...for o in owners: trim(value: o)]` is a
list of strings.

## let

A declaration's body may start with `let name = value, ... in <root>`. Each
use of a name stands for its value, so a rule written once can be used
several times:

```craft
import core;

widget Seats = let
  count = toInt(value: args.count),
  valid = orElse(value: and(a: greaterThanOrEqual(a: count, b: 1), b: lessThanOrEqual(a: count, b: 9)), otherwise: false),
  hint = Text(text: "1 to 9 seats", variant: "caption")
in Column(children: [
  TextInput(label: "Seats", value: args.count, invalid: not(value: valid), onChanged: args.setCount),
  ...if not(value: valid): hint,
]);
```

- `let` comes only at the start of a declaration's body, once.
- A value sees the names before it, and nothing from inside the body: in
  `let n = item.name in ...`, `item` is not the loop variable of a `...for`
  in the body (it reads as host metadata, `item.name`, which is absent).
- A name may stand for a widget, a value or a handler.

## Handlers

A building block's handler argument (`onPressed`, `onChanged`) takes a
handler. A handler that isn't there (`absent`) disables the control.

| Handler                   | When it fires                                                                                                              |
| ------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| `set state.key = value`   | sets the template's state at `key` (and parts after it) to `value`                                                         |
| `event "name" { ... }`    | sends a template event with those arguments, merged with the event's arguments, which win; on A2UI, an action named `name` |
| `args.onSave`             | runs a handler the caller passed: on A2UI, the agent's action or a two-way setter                                          |
| `call handler { ... }`    | fires `handler` with the event's arguments merged with those, which win                                                    |
| `[handler, handler, ...]` | fires each, in order                                                                                                       |

```craft
import core;

widget Rating { stars: 0 } = Row(children: [
  ...for n in [1, 2, 3, 4, 5]: Button(
    variant: "text",
    child: Icon(name: switch greaterThanOrEqual(a: state.stars, b: n) { true: "star", default: "starOff" }),
    onPressed: [set state.stars = n, event "rated" { stars: n }],
  ),
]);

widget Search { query: "" } = Column(children: [
  TextInput(label: "Search", value: state.query, onChanged: set state.query = event.value),
  Button(
    child: Text(text: "Search"),
    onPressed: switch state.query { "": absent, default: call args.onSearch { query: state.query } },
  ),
]);
```

- **When values are computed.** A handler's values are computed when the
  template renders, so they see the state and arguments of that render. A
  handler whose payload reads `event` (a setter's value, or the arguments of
  `event` or `call`) is computed when it fires instead: `event` reads the
  event's arguments, `state` the state as it was when the firing began (so
  setters fired together don't see each other's changes), and arguments,
  `data` and `media` are those of the render. `set state.query = event.value`
  keeps what a field types.
- **Event arguments.** Each control says what it fires with: a
  `TextInput`'s `onChanged` fires with `{value: text}`, a `Checkbox` with
  `{value: checked}`, a `Select` with `{value: option}`; a `Button` fires
  with none. Read them with `event.value`.
- **A2UI two-way binding.** When the agent binds a component's property `p`
  to its data model, A2UI passes a setter `setP` (`value` gives `setValue`).
  Firing it writes the event's `value` to the bound path:
  `onChanged: args.setValue` writes what the user picked, and
  `call args.setTier { value: "" }` writes `""`.
- **Several writes from one change.** A list fires in order, and `call`
  can compute a value from the event:

  ```craft
  import core;

  widget ModeField = Select(
    label: "Mode",
    value: args.mode,
    options: [{label: "Standard", value: "STANDARD"}, {label: "Locked", value: "LOCKED"}],
    onChanged: [
      args.setMode,
      call args.setTier { value: switch event.value { "LOCKED": "", default: absent } },
    ],
  );
  ```

  Picking `Locked` writes `LOCKED` as the mode and clears the tier; picking another mode
  leaves the tier alone, since a setter fired with an absent `value` writes
  nothing.
