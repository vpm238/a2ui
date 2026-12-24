# Three ways to write a screen, one format out

A model can answer a request with a screen in three ways: pick a ready template, write A2UI Express, or write code. This folder defines when to use each one, runs all three through the same code, and tests that components can't steal each other's data.

- [Try the prototype](prototype/): six requests in a trip app, with what was written, the A2UI messages, and eight attacks.
- `npm install && npm test` runs the tests. `npm run build` and `npm run check` build the prototype and use it in a browser. The build needs `craft-engine/web/dist/craft.wasm`.

## Which way for which request

| Way            | Use it when                                                     | Example                                           | Runs code    |
| -------------- | --------------------------------------------------------------- | ------------------------------------------------- | ------------ |
| Decision model | a ready screen fits, and only needs to be picked and filled     | "Is our flight on time?"                          | no           |
| A2UI Express   | the layout is new, and the catalog's functions can do the logic | hotel cost for a number of nights and people      | no           |
| Code mode      | the screen has logic of its own, or reacts to something         | split costs, add more, and work out who pays whom | in a sandbox |

Two things can be used from both Express and code mode:

- **A Craft component**, for a look that the catalog doesn't have and that will be used again.
- **A `Frame`**, for a one-off drawing that no component can do, such as a globe. It is a small HTML page in an iframe, written to a [design guide](prototype/DESIGN.md).

The line between Express and code mode is what was shipped ahead of time. A function that many screens need, such as `sort`, can be added to the catalog, and Express can then use it. Logic that belongs to one screen can't be shipped ahead, and neither can a reaction such as "when the answer comes, do these three things".

### Who picks

1. The developer sets the limit: which templates, components and functions there are, and whether code is allowed at all.
2. A small model picks the way for each request, within that limit. This is the existing `DecisionCascadeRouter` of `a2ui_agent_experimental`.
3. The writing model gets the guide for that way only. If Express can't do the request, it says so, and the request goes to code mode.

We asked a small model to route 22 requests, once each. With the router's own descriptions it picked the right way for 14. With a plain list of what each way can do, it picked right for 19. In two of the three misses, it chose Express for a request that needs code, and step 3 is there to catch those. We haven't tested the three steps together.

## One format out

All three ways give A2UI messages, and `openScreen` in [open_screen.mjs](open_screen.mjs) shows them:

```js
openScreen({messages}, options); // a template, or A2UI Express
openScreen({page}, options); // code mode
```

A page is one file with Markdown for text, JSX for layout and JavaScript for logic:

```jsx
<script>
const [costs, setCosts] = useState([])
useEffect(() => { tools.getCosts().then(setCosts) }, [])
</script>

# Trip costs

{costs.map(c => <Text key={c.id}>{c.what}: {currency(c.amount, "USD")}</Text>)}
<Button onClick={() => send("requestPayments", {costs})}>Send requests</Button>
```

QuickJS can run this without the React library. [runtime.js](runtime.js) has `useState`, `useEffect` and the code that compares two versions of a screen, in about 250 lines. It sends `createSurface`, `updateComponents` and `updateDataModel`. Calls to the app are `callRendererFunction` messages, and taps come back as `action` messages.

## Results

18 screens, one try each. Works means that a program used the screen and got the right result.

| Format                                       | Model    | Works | Tokens |
| -------------------------------------------- | -------- | ----- | ------ |
| Page                                         | mid-size | 18    | 5,534  |
| Page                                         | small    | 18    | 5,968  |
| Express with an optional script              | mid-size | 18    | 6,860  |
| Express with an optional script              | small    | 18    | 7,357  |
| Express alone                                | mid-size | 10    | 12,883 |
| Express alone, with 9 more catalog functions | mid-size | 13    | 6,668  |

- For the other 8 screens, Express alone gave no broken screen. It said each time what was missing.
- The 5 that still fail with more functions all react to something: `signup` and `settings` need two things from one tap, `spending` and `comments` need to run when the screen opens, and `rhythm` needs a timer.
- One loan screen takes 8,126 of the 12,883 tokens, because Express had to list every result ahead of time.
- These are small numbers of our own screens, tried once. They show what each format can express, not how often a model gets it right.

## What OpenAI's Intelligent UI does, and what covers it

From [How we built Intelligent UI](https://openai.com/index/how-we-built-intelligent-ui/).

| It can                                                 | Express alone                   | Code mode                          |
| ------------------------------------------------------ | ------------------------------- | ---------------------------------- |
| Mix Markdown text with components                      | yes, in `Text`                  | yes                                |
| Lay out boxes and text freely                          | catalog layouts only            | catalog layouts only               |
| Keep state, and tie inputs to it                       | yes                             | yes                                |
| Work out values: scale a recipe, a weighted total      | yes, with catalog functions     | yes                                |
| Show or hide by a condition, repeat for a list         | yes                             | yes                                |
| Sort, filter, add and remove                           | if the catalog has the function | yes                                |
| Loops and algorithms: fewest payments, a draft's diff  | no                              | yes                                |
| Several steps on one tap                               | no: one event or one function   | yes                                |
| Run on open, wait for an answer, handle an error       | no                              | yes                                |
| Timers: a clapping rhythm                              | no                              | yes                                |
| Its own small components inside one screen             | no                              | yes                                |
| Charts and drawings: a 5K plot, a watch with its sizes | Craft component or `Frame`      | Craft component or `Frame`         |
| 3D and sound                                           | `Frame`                         | `Frame`                            |
| Images found by a search                               | the app's agent must search     | with a function that the app lends |
| Show the screen while it is being written              | yes, line by line               | **not built**                      |
| Keep a person's input when the screen changes          | yes                             | yes                                |
| Inline HTML                                            | `Frame`                         | `Frame`                            |

What we took from it: one file with Markdown, JSX and JavaScript; a sandbox without a network; a short list of functions that the app lends; HTML for the exceptions only. Their first attempts with ready-made cards and with a language of their own were dropped, which is why code mode uses syntax that models already know.

What we do differently: the code never draws. It gives A2UI, so each platform draws with its own controls.

## No component can read or send another's data

A screen can hold components from several companies. These are the rules, for code mode and Craft alike.

1. **Each component gets the properties on its list, and nothing else.** One value goes back. The app writes the company's name next to it.
2. **Each author's code has its own sandbox and its own A2UI surface.** Two authors never share an interpreter. A Craft component has its own trust isolate in the Rust engine.
3. **No component has a way out.** It has no network, no functions of the app and no frames. An image or link must be an address that it was given, and the app must allow it. So a component that was handed private data by mistake still can't send it to its company.
4. **Once private data is in a screen, nothing in it may reach outside.** The app marks its functions as `private` or `outside`. After a private answer, frames close, and a call that passes data to another company needs a yes from the app or the person.
5. **The app confirms anything with consequences,** and works out the amount from its own data.

How we know: [test/composed.test.mjs](test/composed.test.mjs) has a checkout screen with a bank's component and a hostile one. The hostile component changes `JSON.stringify`, searches its interpreter, calls the app's functions and sends messages to other surfaces. When both share an interpreter, it gets the card number, so the attack works. With the rules above it gets nothing.

### The foundation catalog and the app's own components

- **The catalog has a leak of its own, even without code.** An `Image` whose address contains `${/card}` sends the card number when it loads. The check in this repository's web renderer looks only at the start of the address (`https:`). [policy.mjs](policy.mjs) checks the finished address. Every renderer needs this.
- **One surface is one trust zone.** Any component in a surface can point to any path of its data. That is why each author needs a surface. A2UI has no standard way to put one surface inside another yet.
- **The app's own native components are trusted.** They run in the app's process and can do what the app can. Nothing here protects against them. So a component from another company must be a Craft template or a sandboxed page, never native code.

### The Frame

A sandboxed iframe with a strict content policy isn't closed. We tried 14 ways out in Chromium:

| Way out                                              | Sandbox and policy | With a second frame around it, and no WebRTC |
| ---------------------------------------------------- | ------------------ | -------------------------------------------- |
| Go to another address, by script or by a `meta` tag  | **leaks**          | stopped                                      |
| WebRTC                                               | **leaks**          | stopped                                      |
| The other 11, such as `fetch`, images, forms, popups | stopped            | stopped                                      |

We couldn't test DNS lookups made ahead of time, because the test browser doesn't make them. So a frame is never open in a screen that holds private data.

## Where the code runs

QuickJS, compiled to WebAssembly, on every platform. What surrounds it is the strongest separate process that the platform has. [craft_sandbox](../craft_sandbox/README.md) has the reasons and sources. Only the browser version is built.

| Platform                           | The code runs in                                | A `Frame` is               |
| ---------------------------------- | ----------------------------------------------- | -------------------------- |
| Web                                | a worker in a hidden, sandboxed iframe          | two nested iframes         |
| Android phone, tablet, TV, headset | `JavaScriptSandbox`, a separate process         | a `WebView`, network off   |
| iPhone, iPad, Vision Pro           | a hidden `WKWebView`, which has its own process | a `WKWebView`, network off |
| Watches                            | the paired phone, or a server                   | not available              |
| Glasses                            | the phone                                       | not available              |
| Apple TV                           | a server                                        | not available              |

React Native, Lynx and Flutter apps use the row of the device they are on, through a plugin. The app's own JavaScript engine never runs this code.

## What isn't done

- Nothing here ran on a phone. The renderer is a small one for the web, written for this test.
- Showing a page while it is being written isn't built.
- `regex` runs in the app with a pattern that the screen gives. A slow pattern can freeze the app.
- Two components that work together could still signal through timing. Neither has a way out, so neither can pass it on.
- Nobody outside has reviewed the security.
