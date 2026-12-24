// Copyright 2024 Google LLC
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     https://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {test} from 'node:test';

import {compile} from '../compile.mjs';
import {start} from '../headless.mjs';

const example = name => readFileSync(new URL(`../examples/${name}.page`, import.meta.url), 'utf8');
const script = (code, body) => `<script>\n${code}\n</script>\n\n${body}\n`;

test('a page without real logic needs no sandbox', async () => {
  const page = await start(example('tip'));
  assert.equal(page.page.logic, null);
  assert.match(page.text(), /Each person pays \$32\.20\./);
  await page.click('+');
  assert.match(page.text(), /4 people/);
  assert.match(page.text(), /\$24\.15/);
  await page.change('Slider', 'Tip', 0);
  assert.match(page.text(), /\$21\.00/);
});

test('logic runs in the sandbox, and shows its state before it waits for a tool', async () => {
  let answer;
  const tools = {
    searchFlights: ({to}) =>
      new Promise(resolve => {
        answer = () =>
          resolve([
            {id: 2, airline: `${to} Air`, price: 300, minutes: 90},
            {id: 1, airline: 'Low Air', price: 120, minutes: 45},
          ]);
      }),
  };
  const page = await start(example('flights'), {tools});
  await page.change('TextField', 'To', 'Rome');
  const search = page.click('Search');
  while (!answer) await new Promise(resolve => setTimeout(resolve, 1));
  assert.ok(page.find('Button', 'Searching').props.disabled);
  answer();
  await search;
  assert.match(
    page.text(),
    /2 flights \| Low Air \| 1 h \| \$120\.00 \| Rome Air \| 2 h \| \$300\.00/,
  );
  await page.click('Low Air', 'Card');
  assert.deepEqual(page.sent, [['book', {id: 1}]]);
  assert.deepEqual(page.errors, []);
});

test('a handler sees the state from before it, as in React', async () => {
  const page = await start(
    script(
      'const [a, setA] = useState(1)\nconst [b, setB] = useState(0)',
      '<Text>{a}/{b}</Text>\n<Button onClick={() => { setA(a + 1); setB(a) }}>Go</Button>\n<Button onClick={() => { setA(x => x + 1); setA(x => x + 1) }}>Twice</Button>',
    ),
  );
  await page.click('Go');
  assert.match(page.text(), /2\/1/);
  await page.click('Twice');
  assert.match(page.text(), /4\/1/);
});

test('0 and an empty text are false, as in JavaScript', async () => {
  const page = await start(
    script(
      'const [n, setN] = useState(0)\nconst [s, setS] = useState("")',
      '{n ? "some" : "none"}\n\n{s ? <Text>text</Text> : <Text>empty</Text>}\n\n<Button onClick={() => setN(n + 1)}>+</Button>',
    ),
  );
  assert.match(page.text(), /none \| empty/);
  await page.click('+');
  assert.match(page.text(), /some \| empty/);
});

test('effects run at the start and when what they need changes', async () => {
  const asked = [];
  const page = await start(
    script(
      'const [id, setId] = useState(1)\nconst [name, setName] = useState(null)\nuseEffect(() => { tools.load({id}).then(setName) }, [id])',
      '<Text>{name ?? "Loading"}</Text>\n<Button onClick={() => setId(id + 1)}>Next</Button>',
    ),
    {tools: {load: ({id}) => (asked.push(id), `Person ${id}`)}},
  );
  assert.equal(page.text(), 'Person 1 | Next');
  await page.click('Next');
  assert.equal(page.text(), 'Person 2 | Next');
  assert.deepEqual(asked, [1, 2]);
});

test('rows inside rows, with a value that only the sandbox can work out', async () => {
  const page = await start(
    script(
      'const [days, setDays] = useState([{name: "Mon", stops: [{t: "a"}, {t: "b"}]}, {name: "Tue", stops: [{t: "c"}]}])\nconst code = s => s.t.charCodeAt(0)',
      '{days.map((d, i) => <Card title={d.name}>{d.stops.map(s => <Text>{d.name} {code(s)}</Text>)}<Button onClick={() => setDays(days.filter((_, j) => j !== i))}>x{i}</Button></Card>)}',
    ),
  );
  assert.equal(page.text(), 'Mon | Mon 97 | Mon 98 | x0 | Tue | Tue 99 | x1');
  await page.click('x0');
  assert.equal(page.text(), 'Tue | Tue 99 | x0');
});

test('a value that a condition hides is not worked out', async () => {
  const page = await start(
    script(
      'const [rows, setRows] = useState(null)\nconst [open, setOpen] = useState({})',
      '{rows && <Card title={rows.map(r => r.n).sort().join()}>{rows.map(r => <Row>{open[r.n] ? <Text>{r.more.join("+").repeat(2)}</Text> : <Button onClick={() => setOpen({...open, [r.n]: r.more})}>{r.n}</Button>}</Row>)}</Card>}\n<Button onClick={() => setRows([{n: "b"}, {n: "a", more: [1, 2]}])}>load</Button>',
    ),
  );
  assert.equal(page.text(), 'load');
  await page.click('load');
  assert.equal(page.text(), 'a,b | b | a | load');
  await page.click('a');
  assert.equal(page.text(), 'a,b | b | 1+21+2 | load');
  assert.deepEqual(page.errors, []);
});

test('what it cannot do is an error with a line and a hint', () => {
  const fails = (source, pattern) => assert.throws(() => compile(source), pattern);
  fails('<Txt>hi</Txt>', /Line 1: There is no <Txt>\. Did you mean Text\?/);
  fails('Hello\n\n<div>hi</div>', /Line 3: There is no <div>\. HTML goes inside <Html>/);
  fails(
    '<Button onClik={() => send("a")}>x</Button>',
    /no property onClik\. Did you mean onClick\?/,
  );
  fails('{nme}', /Nothing is called nme/);
  fails(script('import x from "y"', 'Hi'), /Line 2: Nothing can be imported/);
  fails(
    script('const [n, setN] = useState(0)', '<Button onClick={setN(1)}>x</Button>'),
    /Write \(\) =>/,
  );
  fails(script('const r = useRef(0)', 'Hi'), /There is no useRef/);
});

test('a page can use the names that the compiler uses itself', async () => {
  const page = await start(
    script(
      'const [state, setState] = useState(1)\nconst effects = 2\nfunction set(v) { setState(v * effects) }\nfunction handle() { set(state) }',
      '<Text>{state}</Text>\n<Button onClick={handle}>go</Button>',
    ),
  );
  await page.click('go');
  assert.equal(page.text(), '2 | go');
});

test('code cannot reach the network or call a tool that the app did not give', async () => {
  const page = await start(
    script(
      'const [n, setN] = useState("")\nasync function go() { setN(typeof fetch); }\nasync function steal() { await tools.deleteAccount() }',
      '<Text>{n}</Text>\n<Button onClick={go}>go</Button>\n<Button onClick={steal}>steal</Button>',
    ),
  );
  await page.click('go');
  assert.match(page.text(), /^undefined/);
  await page.click('steal');
  assert.match(page.errors[0], /The app has no tool deleteAccount/);
});

test('an endless loop is stopped', async () => {
  const page = await start(
    script(
      'const [n, setN] = useState(0)\nfunction go() { while (true) {} }',
      '<Text>{n}</Text>\n<Button onClick={go}>go</Button>',
    ),
  );
  await page.click('go');
  assert.match(page.errors[0], /interrupted/);
});
