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

{{components}}
