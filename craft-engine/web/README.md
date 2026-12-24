# Craft on the web

Draws Craft templates in the browser. The engine is the Rust core compiled to WebAssembly. The code
around it is plain JavaScript modules with no dependencies and no build step.

## Run the demo

You need Rust and Node 20 or later.

```sh
rustup target add wasm32-unknown-unknown
./web/build.sh
node web/serve.mjs
```

Open http://localhost:8080. Edit the template, change the flight's status, or drag the width, and
watch the patch that the engine returns. `wasm-opt`, from
[Binaryen](https://github.com/WebAssembly/binaryen), makes the engine smaller if it is installed.

## Use it in a page

```js
import {loadCraft} from './src/engine.js';
import {mount} from './src/dom.js';

const craft = await loadCraft(fetch('dist/craft.wasm'));
const engine = craft.createEngine();
engine.setBuildingBlocks('core', {Text: {}, Column: {}, Button: {}});
engine.addLibrary(
  'hello',
  `import core;
   widget Hello { count: 0 } = Column(gap: 8, children: [
     Text(text: concat(a: "Hello ", b: args.name)),
     Button(
       child: Text(text: concat(a: "Clicked ", b: state.count)),
       onPressed: [set state.count = add(a: state.count, b: 1), event "clicked" {}],
     ),
   ]);`,
);

engine.trustLibrary('hello'); // Your own templates. For others, use limitLibrary.

const view = mount({
  engine,
  container: document.querySelector('#app'),
  library: 'hello',
  widget: 'Hello',
  args: {name: 'Ada'},
  onEvent: event => console.log(event.name, event.arguments),
});

view.setArguments({name: 'Grace'});
```

1. `setArguments` and `setData` show new values and touch only the elements that changed.
2. `reload` shows new versions of the templates after `engine.addLibrary`. Local state of templates
   that didn't change is kept.
3. `blocks` adds building blocks of your own, or replaces Craft's. A block is an object with
   `create(props)` and `update(element, props)`. Declare its name with `setBuildingBlocks` too.
4. `dispose` frees the surface. If you forget, the browser's garbage collector does it later.

## Use it with React

```jsx
import {Craft} from './src/react.js';
import {reactDomBlocks} from './src/react_dom_blocks.js';

<Craft
  open={() => engine.open('hello', 'Hello')}
  blocks={reactDomBlocks}
  args={{name}}
  media={{width, height}}
  onEvent={onEvent}
/>;
```

Each node is a component that subscribes to its own props, so React renders only the nodes that a
patch names. `react.js` never names an HTML element. That is what makes it the starting point for
[React Native and Lynx](../docs/react-native-and-lynx.md).

`react_dom_blocks.js` is a sample set of blocks with less styling than the DOM ones, and its
`LazyList` shows every item.

## Two builds of the engine

`craft.wasm` reads templates as source. `craft_player.wasm` only loads compiled ones, and is
smaller. Compile with `cargo run -p craft-cli -- compile card.craft`, and pass the bytes to
`addLibrary` as a `Uint8Array`.

## Tests

```sh
cd web
npm install
npm test
```

They run the engine in Node, and the demo, typing, a list of 5,000 rows and React in Chromium. If
Playwright has no browser yet, run `npx playwright install chromium` first.
