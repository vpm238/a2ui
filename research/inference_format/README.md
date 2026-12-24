# Pick a screen or write one, and always send A2UI

A model can answer a request with a screen. This folder defines how that screen is made, runs it, keeps it from leaking data, and saves it for next time.

- [Try the prototype](prototype/): eleven requests in a trip app, with what was written, the A2UI messages, and eight attacks.
- `npm install && npm test` runs the tests. `npm run build` and `npm run check` build the prototype and use it in a browser. The build needs `craft-engine/web/dist/craft.wasm`.

## Build, configure, run, learn

1. **Build** what screens are made of: the catalog of components (foundation components, and Craft components for what is missing), the list of functions, and ready screens that a decision model can pick.
2. **Configure** the agent: which models it uses, the guides (skills) they get, whether they may write business logic, and whether that logic runs on the device or on a server.
3. **Run** each request. The agent picks a ready screen or writes a new one. The device shows it with one A2UI renderer. A sandbox runs business logic, the Craft engine draws Craft components, and nothing can leak data.
4. **Learn** from what happened. Screens that people used become ready screens, and drawings that keep coming back become Craft components. That goes back into step 1.

### What to use when

Everything is allowed and nothing is missing. Then take the first line that fits:

| Situation                                              | Use                                                           | What is sent to the device |
| ------------------------------------------------------ | ------------------------------------------------------------- | -------------------------- |
| A ready screen fits                                    | **Pick**: a decision model, on the device if it can run there | A2UI JSON                  |
| No screen fits, and the catalog's functions are enough | **Write**, without business logic                             | A2UI JSON                  |
| The screen needs business logic                        | **Write**, with business logic, on the device                 | Code, for the sandbox      |
| The same, but the device has no safe sandbox           | **Write**, with business logic, on a server                   | A2UI JSON, after each tap  |

The aim is to move requests up this table over time. Writing is for what is new. Whatever comes back gets picked.

### One language for writing, with or without logic

Today there are two languages for writing: A2UI Express, without logic, and pages in the style of React ("code mode"). A page can do everything that Express can, so we tried whether one is enough. [compile_plain.mjs](compile_plain.mjs) turns a page into plain A2UI JSON if the catalog's functions can do its logic. If they can't, it says why, and the page is run as code. The model doesn't have to choose, and an app that allows no logic gets a guarantee from the compiler, not from the model.

| Test                                               | Express      | Page, the same screens |
| -------------------------------------------------- | ------------ | ---------------------- |
| 4 prototype screens without logic, written by hand | 868 tokens   | 558 tokens             |
| 9 test screens that a mid-size model wrote in both | 4,757 tokens | 2,510 tokens           |
| The loan calculator, by the same model             | 8,126 tokens | 282 tokens             |

Of the 18 test screens, 3 compile to plain A2UI for each of the two models, and each passes the same check as the code version. The other 15 use logic that the catalog lacks, such as sorting, waiting for an answer, or two changes on one tap. Those screens were chosen to need logic, so everyday screens should do better. We haven't measured that.

So we would write new guides for the page language only. Express keeps two advantages until the page language has them too: it can show a screen while it is being written, and it has tested compilers in Python, TypeScript and Dart. `compile_plain.mjs` is a prototype in JavaScript, and has no form checks and no lists that grow.

### Business logic on the device or on a server

The page and its A2UI messages are the same in both. [test/server.test.mjs](test/server.test.mjs) runs five screens of the prototype both ways, uses every control, and compares all messages.

|                      | Logic runs on the device                      | Logic runs on a server, JSON is sent                        |
| -------------------- | --------------------------------------------- | ----------------------------------------------------------- |
| After a tap          | Answers at once. Our browser test took 0.4 ms | Waits for the network each time                             |
| Without a connection | Logic keeps working                           | Logic stops                                                 |
| Private data         | Can stay on the device                        | The server needs it, so the app must allow that             |
| Server               | Keeps nothing for an open screen              | Keeps the state of every open screen                        |
| Safety               | Needs a strong sandbox on the device          | No downloaded code on the device                            |
| Use it for           | Web, phones, tablets                          | Apple TV, some watches, and apps that may not download code |

[serve_pages.mjs](serve_pages.mjs) is the server and [remote_page.mjs](remote_page.mjs) the device's side. It is a test server: one process, and no sign-in. A real one needs a sandbox for each open screen. [Agent Substrate](https://docs.cloud.google.com/kubernetes-engine/ai-ml/about-agent-substrate) looks like a good fit. Its documentation says that it runs each session in a gVisor sandbox or a small virtual machine, blocks outbound traffic by default, and can suspend a session until the next request. It states under a second to resume, which someone would notice after a tap. We haven't tried it.

### Saving screens, so that they can be picked

[saved_screens.mjs](saved_screens.mjs) keeps the page and not the data. A page gets its data as `props`, so the same screen works with new data.

| Who can be offered it  | When                                                                                                     |
| ---------------------- | -------------------------------------------------------------------------------------------------------- |
| This conversation      | At once, if the screen worked and the person didn't turn it down                                         |
| The same person, later | After they used it: they booked, sent, or opened it again. The page must hold none of their data         |
| Everyone               | After three people used a screen of the same kind, and somebody at the app read this one and approved it |

- **Silence is not a yes.** Someone who closes a poor screen without a word would otherwise get it again. So a later conversation needs a sign that it was useful.
- **Turned down means gone, for that person.** If they ask for a change, the changed screen takes its place.
- **No data in a saved page.** The store looks for every value that the page was given, such as a name or a seat. If one stands in the page itself, the page stays in its conversation. A value that the model rephrased isn't found, which is one reason for the approval.
- **Saved code gets no extra trust.** It runs in the same sandbox, with the same limits, as code that was just written.
- **A new catalog version** takes older screens out of the list until they are checked again.

Not tested: how well a decision model picks from a list that keeps growing.

### What to record

For each request, record: the request, what was picked or written, the messages and taps, errors and time taken, and how it ended (used, changed, turned down, left). [ATIF](https://atif.harborframework.com/), the open format for agent sessions from the Harbor project, fits the agent's part. The screen's part can go into an extension of it. We found nothing about private data or feedback in the ATIF pages that we read. So answers of functions marked `private` must be left out before anything is stored, and the outcome needs a field of our own. None of the recording is built.

### Why each piece exists

Most screens need only A2UI and the foundation catalog. Each other piece is there for one thing that is missing.

| Step  | When this is missing                        | Use this         | What it is                                                                                                                          |
| ----- | ------------------------------------------- | ---------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| Build | A component, to use again                   | Craft            | A language for making new components. A2UI's JSON can place a component, but can't describe how a new one looks.                    |
| Run   | Nothing: a ready screen fits                | Decision model   | A small model picks the ready screen. The fastest way.                                                                              |
| Run   | A layout                                    | A2UI Express     | A short way to write A2UI. It arranges the catalog's components and functions.                                                      |
| Run   | Business logic                              | Code mode        | JavaScript, for logic that the catalog's functions can't express. The most freedom.                                                 |
| Run   | A drawing that can't be made as a component | Generated iframe | A small HTML page inside the screen. The last resort.                                                                               |
| Run   | Something only the app can do               | The bridge       | The app's list of native functions: its data, a payment, the camera. All three ways use it, and nothing off the list can be called. |

Craft builds from basic blocks such as boxes, text and buttons. A new device ability, such as a camera or a map, still needs a native component that ships with the app.

### The bridge to native capabilities

Every native capability goes through one bridge, whichever way the screen was configured. Only a function on the app's list can be called, and the app's own code runs it. Functions that only calculate, such as `formatCurrency`, run in the renderer.

| Called from                       | How                                                                                | Example                                 |
| --------------------------------- | ---------------------------------------------------------------------------------- | --------------------------------------- |
| Ready template, A2UI Express      | An action on the screen names a function                                           | `openUrl(...)`                          |
| Code mode                         | `await tools.name({...})`, sent out of the sandbox as `callRendererFunction`       | `tools.getSeats()`, `tools.takePhoto()` |
| Craft component, generated iframe | Not at all. They give a tap or a value back to the screen, which may then call one | a tapped seat                           |

An action can also send an event to the app or the agent, such as "book". The app asks the person before it does anything that matters.

## The ways in detail

| Way            | Use it when                                                     | Example                                           | Runs code    |
| -------------- | --------------------------------------------------------------- | ------------------------------------------------- | ------------ |
| Decision model | a ready screen fits, and only needs to be picked and filled     | "Is our flight on time?"                          | no           |
| A2UI Express   | the layout is new, and the catalog's functions can do the logic | hotel cost for a number of nights and people      | no           |
| Code mode      | the screen has logic of its own, or reacts to something         | split costs, add more, and work out who pays whom | in a sandbox |

Any of the three can also use two kinds of extra piece. They sit inside a screen and aren't a fourth way to write one:

- **A Craft component**, for a look that the catalog doesn't have and that will be used again. A person or a model writes it once, before any request. The app's team adds it to the catalog, and a screen then only names it.
- **A generated iframe**, for a one-off drawing that no component can do, such as a globe. The model writes its HTML for one request. It can also be saved in a template. See [Generated iframes](#generated-iframes).

The prototype has an example of each combination:

|                | Foundation components only | With a Craft component        | With a generated iframe               |
| -------------- | -------------------------- | ----------------------------- | ------------------------------------- |
| Decision model | flight status              | boarding pass with a bar code | where a flight goes, on a saved globe |
| A2UI Express   | hotel cost                 | who owes what, as a chart     | route on a globe                      |
| Code mode      | packing list               | seat picker, split costs      | globe with the distance of each leg   |

The line between Express and code mode is what was shipped ahead of time. A function that many screens need, such as `sort`, can be added to the catalog, and Express can then use it. Logic that belongs to one screen can't be shipped ahead, and neither can a reaction such as "when the answer comes, do these three things".

### Generated iframes

A generated iframe is one component inside a normal screen. The model writes a small HTML page for it, following a [design guide](prototype/DESIGN.md). Everything around it stays A2UI, drawn with native controls.

All three ways can hold one, through the same `Frame` component. In A2UI Express, the HTML is a text property:

```
root = Column([globe, chosen])
globe = Frame(html=r"""<canvas></canvas><script>…</script>""", data=$/stops, value=$/selected)
```

A ready template can hold the same, with HTML that a model wrote earlier. Only the data is new.

In code mode, the HTML is a block beside the page, and its name is a variable:

```jsx
<Frame html={globe} data={stops} value={selected} onChange={setSelected} />

<html name="globe"><canvas></canvas><script>…</script></html>
```

The result is the same A2UI component, `{"component": "Frame", "html": "…", "data": …, "value": …}`. The only difference is where a tap in the iframe goes: in Express and in a template it sets a value in the data model, and in code mode it runs the page's code.

There are two kinds of iframe on the web, and only one of them is generated:

|               | Generated iframe          | Sandbox iframe                     |
| ------------- | ------------------------- | ---------------------------------- |
| Holds         | HTML that the model wrote | The worker that runs a page        |
| People see it | Yes, as part of a screen  | No, it is hidden and shows nothing |
| Used in       | All three ways            | Code mode only                     |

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

## How data is kept from leaking

Treat every page, component and iframe as if an attacker wrote it. A model can be tricked by text that it reads, and a company can send a harmful component. So nothing depends on the code being good. A page without business logic has no code to run, but lines 2, 3 and 4 still apply to it.

| A way out for data                     | What stops it                                                                                               | Tested in                            |
| -------------------------------------- | ----------------------------------------------------------------------------------------------------------- | ------------------------------------ |
| 1. Code sends it over the network      | The interpreter has no network functions. There is no `fetch`, storage or page in it                        | `safety.test.mjs`                    |
| 2. An image or link address carries it | The app checks each finished address against its list                                                       | `safety.test.mjs`, prototype         |
| 3. A call passes it to a company       | Only functions on the list can be called. After private data came in, a call to another company needs a yes | `composed.test.mjs`                  |
| 4. A generated iframe sends it         | It has its own origin and no network, and it closes before private data comes in                            | `composed.test.mjs`, prototype       |
| 5. Another component reads it          | Each author has an interpreter and an A2UI surface of its own, and gets only the properties on its list     | `composed.test.mjs`, prototype       |
| 6. A Craft component sends it          | Craft has no network, images, links or functions. The engine refuses any read of something it wasn't given  | prototype, `craft-engine/`           |
| 7. The code reaches the app's memory   | It runs in a separate worker on the web, and in a separate process on phones                                | `safety.test.mjs`; phones not tested |
| 8. Code on a server receives it        | A private answer isn't sent there unless the app allows it                                                  | `server.test.mjs`                    |
| 9. A saved screen shows it to others   | A page with data in it is not saved beyond its conversation                                                 | `saved.test.mjs`                     |

One way stays open on purpose: a page can send an event to its own app, with anything that the page can see. So the app must treat an event as untrusted. It must not pass one on to another company without asking.

### The rules for components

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

### Why a generated iframe is closed twice

A sandboxed iframe with a strict content policy isn't closed. We tried 14 ways out in Chromium:

| Way out                                              | Sandbox and policy | With a second frame around it, and no WebRTC |
| ---------------------------------------------------- | ------------------ | -------------------------------------------- |
| Go to another address, by script or by a `meta` tag  | **leaks**          | stopped                                      |
| WebRTC                                               | **leaks**          | stopped                                      |
| The other 11, such as `fetch`, images, forms, popups | stopped            | stopped                                      |

We couldn't test DNS lookups made ahead of time, because the test browser doesn't make them. So a generated iframe is never open in a screen that holds private data.

## Are the messages valid A2UI

`writing/validate.py` checks the messages of the writing test against the v1.0 schemas (`uv run --with jsonschema-rs writing/validate.py writing/samples/*/messages.json`, after `node writing/check.mjs FOLDER --keep`).

| Format                                       | Messages | Screens with an invalid message                                  |
| -------------------------------------------- | -------- | ---------------------------------------------------------------- |
| Page with code, both models                  | 216      | 0 of 36                                                          |
| Express with an optional script, both models | 374      | 0 of 36                                                          |
| Express with nine more functions             | 13       | 2 of 13                                                          |
| Express alone                                | 9        | 1 of 9. The tenth screen, `loan`, is too large for the validator |

Two faults explain them:

1. **The Express compiler wraps inner functions.** When an action's function has another function as an argument, the compiler of this repository wraps the inner one in `functionCall`, as if it were an action too. The schema wants a plain call there. This makes two screens of the set with nine more functions invalid. The compiler needs a fix.
2. **Our guide left out allowed values.** It lists `compare(a, b, op)` without saying that `op` is `gt` or `lt`. The model wrote `">"` in `cart` and `">="` in `loan`. A guide must list such values.

The renderer in this folder accepts both, so these screens work here and count as working in the results above. A strict renderer could fail on them.

## Where the code runs

QuickJS, compiled to WebAssembly, on every platform. What surrounds it is the strongest separate process that the platform has. [craft_sandbox](../craft_sandbox/README.md) has the reasons and sources. Only the browser version is built.

| Platform                           | The code runs in                                | A generated iframe is      |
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
- Recording what happened isn't built. The store for saved screens is in memory only, and no app uses it yet.
- The server for business logic is a test server.
- `regex` runs in the app with a pattern that the screen gives. A slow pattern can freeze the app.
- Two components that work together could still signal through timing. Neither has a way out, so neither can pass it on.
- Nobody outside has reviewed the security.
