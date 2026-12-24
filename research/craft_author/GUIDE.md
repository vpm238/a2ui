# How to write a page

Write one page: text, components and logic together. It looks like MDX with React.

```jsx
# Flights to {to}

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
    <Text bold>{currency(flight.price)}</Text>
  </Card>
)
</script>

<TextField label="To" value={to} onChange={setTo} />
<Button onClick={search} disabled={loading}>{loading ? "Searching" : "Search"}</Button>
{cheapest.length === 0 && <Text size="caption">Nothing yet</Text>}
{cheapest.map(f => <Flight flight={f} />)}
```

## Rules

1. Put state, calculations, functions and your own components in one `<script>`. Everything after it is what people see.
2. Use `useState`, `useEffect` and plain JavaScript. There are no other hooks, and nothing to import.
3. Your own components take properties and only return a view. State goes at the top of the script, not inside them.
4. `await tools.name({...})` asks the app for something. `send("name", {...})` tells the app that the person chose something. Use both only in handlers and `useEffect`.
5. `onChange` gives the new value: `onChange={setTo}` is enough.
6. There is no `className`, `style`, `div` or `span`. The components look good without settings.
7. Only if no component can show it, such as a drawing, write `<Html height={200}>{`...`}</Html>`. It has no access to the page.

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

## Formats

`currency(12.5, "USD")`, `number(1234.5, 1)`, `percent(0.25)`, `date("2026-12-24", "medium")` (medium, short, weekday, time), `plural(3, "flight")`.
