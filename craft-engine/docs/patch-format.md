# Patch format

The engine never touches a view. It returns a patch: the few changes that make the screen match the
template. An adapter for a platform applies it. This page is all an adapter needs to know.

## A patch

`render`, `build` and `release` return this JSON:

```json
{
  "changes": [
    {"op": "create", "id": 2, "type": "core::Text", "props": {"text": "Hide details"}},
    {
      "op": "create",
      "id": 1,
      "type": "core::Button",
      "props": {"child": {"$node": 2}, "onPressed": {"$handler": 3}}
    },
    {"op": "root", "id": 1}
  ],
  "removed": [],
  "errors": []
}
```

Apply `changes` in order, then forget the views and builders in `removed`. Views,
handlers and builders share one series of numbers, so an id never means two things. The operations are:

1. `create`: make a view of `type` with `props`. Every node that `props` refers to exists by then.
2. `update`: change the view `id`. `set` holds the new and changed props, and `unset` lists the
   names of props that are gone.
3. `root`: show the view `id` at the top of the surface.
4. `item`: show the view `id` for the item `key` of `builder`. See [builders](#builders).

A view keeps its id for as long as it has the same type in the same place, so its native state
(focus, scroll position, a running animation) survives an update. In a list, the views before and
after an inserted item keep theirs too.

`errors` lists what failed in the templates, as `{"kind", "message"}`. The message names the
template and line. The rest of the UI still renders, and a node of type `craft::Error` stands where
the failure was.

## Values in props

A prop is a plain JSON value, a list or an object, and any of these can be inside:

1. `{"$node": 2}`: the view with this id.
2. `{"$handler": 3}`: something to call when an event happens. Call `fire(3, arguments)`. The id
   stays the same when the handler's content changes, so there is nothing to register again. A
   button whose handler would do nothing has no such prop, so show it disabled.
3. `{"$builder": 4}`: makes views on demand.

An object key that starts with `$` in the template's own data arrives with one more `$`. Data from
an agent can therefore never pass for a handler or a node. Take that extra `$` off.

`1` is an integer and `1.0` a double. A prop whose value is absent isn't sent.

Two types don't come from the app's building blocks:

1. `craft::Error`, with the props `kind` and `message`.
2. `craft::Host`, with the prop `id`: a view the app passed in with `{"$hostWidget": "id"}`.

## Events

`fire(handler, arguments)` runs a handler. The arguments are what the control reports, such as
`{"value": "new text"}`. It returns a reaction:

```json
{
  "events": [{"event": "changeFlight", "arguments": {"flight": "UA 523"}}],
  "errors": [],
  "patch": {"changes": [], "removed": [], "errors": []}
}
```

1. `events`: what the app must act on. `{"event": name}` comes from the template, and
   `{"handler": id}` is a handler that the app passed in with `{"$onHost": "id"}`.
2. `patch`: what changed on screen because the handler set local state. The app isn't involved.

## Builders

A lazy list doesn't create all its rows. For each row that comes into view, call
`build(builder, key, item)`. The patch it returns ends with an `item` operation that names the row's
view, unless the view is the one shown before; so remember the view of each key. When the row leaves the screen, call
`release(builder, key)`.

A later `render` updates the rows that are still built. When the items themselves change, call
`build` again for the rows in view, with their new items.

Pass each item exactly as it was in the patch: with its `{"$handler": …}` references, and without
taking the extra `$` off its keys. The engine puts the handlers back, so a button in a row can use a
handler that its item carries. An item can't carry widgets or builders; make those in the builder's
body.

A list that moves a row may show it in its new place before it drops the old one. Release a key only
when nothing shows it any more.

## Order of calls

1. Open a surface, and set its arguments, data and media.
2. Call `render` and apply the patch.
3. After any later change of arguments, data or media, call `render` again. `set_media` says
   whether a resize matters: within one size class it doesn't.
