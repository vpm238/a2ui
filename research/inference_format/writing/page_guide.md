# How to write a page

Write one page: text, components and logic together. It looks like MDX with React.

```jsx
# Flights

<script>
const [to, setTo] = useState("Oslo")
const [flights, setFlights] = useState([])
const [loading, setLoading] = useState(false)
const cheapest = [...flights].sort((a, b) => a.price - b.price)

async function search() {
  setLoading(true)
  setFlights(await tools.searchFlights({to}))
  setLoading(false)
}

const Flight = ({flight}) => (
  <Card title={flight.airline} onClick={() => send("book", {id: flight.id})}>
    <Text textStyle="sys-typescale-title">{currency(flight.price)}</Text>
  </Card>
)
</script>

<TextField label="To" value={to} onChange={setTo} />
<Button onClick={search} disabled={loading}>{loading ? "Searching" : "Search"}</Button>
{cheapest.length === 0 && <Text>Nothing yet</Text>}
{cheapest.map(f => <Flight key={f.id} flight={f} />)}
```

## Rules

1. Put state, calculations, functions and your own components in one `<script>`. Everything after it is what people see. A page without state or logic has no script.
2. Use `useState`, `useEffect` and plain JavaScript, also `setTimeout` and `setInterval`. There are no other hooks, and nothing to import. There is no DOM and no network.
3. `await tools.name({...})` asks the app for something. `send("name", {...})` tells the app that the person chose something. Use both only in handlers and `useEffect`.
4. `onChange` gives the new value: `onChange={setTo}` is enough. OptionSelector and SegmentedButton take and give one value: `value={by} onChange={setBy}`.
5. Text of Text, Button and Badge goes between the tags. So do the children of Column, Row, Card and Dialog.
6. There is no `className`, `style`, `div` or `span`. The components look good without settings.
7. Show amounts with `currency(12.5, "USD")`, numbers with `number(1234.5, 1)` and dates with `date("2026-12-24", "MMM d")`. They give text to show, not to calculate with.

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

A star marks what is needed. All have `visible`. `options` of OptionSelector are texts or `{label, value}`, of RadioButton `{label, value}`, of SegmentedButton `{labelText, value}`. ProgressIndicator goes from 0 to 100, with `behavior` "determinate". A slider has no label but `leadingText`. `action` is `onClick` or `onChange` here.
