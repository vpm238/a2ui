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

// Keeps screens that a model wrote, so that a decision model can pick them later. Then nothing is written again.
//
// A saved screen is the page without its data: the data comes in as `props`, and is new each time.
// Who can be offered it grows step by step:
// - `session`: this conversation. Every screen that worked, unless the person turned it down.
// - `person`: later conversations of the same person. After it was used, and if it holds none of their data.
// - `everyone`: after several people used a screen of the same kind, and somebody at the app approved this one.
// Private data in a layout, or a harmful page, can then not reach another person by itself.
import {randomUUID} from 'node:crypto';

const PEOPLE = 3; // how many people must have used a kind of screen before one is proposed for everyone
const MOST = 200; // how many screens one person keeps
const SHORT = 3; // shorter values, such as "3", are in too many layouts by chance

/** The values in the data that also stand in the page. A layout that holds any of them is no template. */
export function dataInside(page, given) {
  const found = [];
  (function look(value) {
    if (value !== null && typeof value === 'object') return Object.values(value).forEach(look);
    const text = String(value);
    if (/^(string|number)$/.test(typeof value) && text.length >= SHORT && page.includes(text))
      found.push(text);
  })(given);
  return found;
}

export function savedScreens({catalog, now = Date.now} = {}) {
  const screens = new Map();
  const get = id => screens.get(id) ?? raise(`There is no saved screen ${id}`);
  const raise = message => {
    throw new Error(message);
  };
  const disliked = (it, person) => it.no.has(person);

  return {
    /** Keeps a written screen. `kind` is the same for requests that are alike, such as `hotel cost`. `given` is all
     * data that the page got: its `props`, and the answers of tools. */
    wrote({ask, kind = ask, page, given = {}, person, session, replaces}) {
      const id = randomUUID();
      const it = {
        id,
        ask,
        kind,
        page,
        needs: Object.keys(given.props ?? {}),
        catalog,
        person,
        session,
      };
      Object.assign(it, {reach: 'session', inside: dataInside(page, given), used: new Set(), no: new Set(), at: now()}); // prettier-ignore
      screens.set(id, it);
      // The person asked for a change, so the new screen takes the place of the old one for them.
      if (replaces) this.disliked(replaces, {person});
      const mine = [...screens.values()].filter(s => s.person === person && s.reach !== 'everyone');
      mine.sort((a, b) => a.at - b.at);
      for (const old of mine.slice(0, Math.max(0, mine.length - MOST))) screens.delete(old.id);
      return id;
    },
    /** The person did with the screen what it is for: booked, sent, or opened it again. Seeing it is not enough. */
    used(id, {person}) {
      const it = get(id);
      it.at = now();
      it.no.delete(person);
      it.used.add(person);
      if (it.reach === 'session' && it.person === person && it.inside.length === 0) it.reach = 'person'; // prettier-ignore
    },
    /** The person said no, or asked for a change. It isn't offered to them again. */
    disliked(id, {person}) {
      const it = get(id);
      it.used.delete(person);
      it.no.add(person);
      // What its own writer turned down is of no use to others, unless it was approved for them.
      if (it.person === person && it.reach !== 'everyone') screens.delete(id);
    },
    /** Kinds of screen that enough people had written for them, and used. Somebody at the app reads the page before it goes to everyone. */
    proposed() {
      const same = Map.groupBy(
        [...screens.values()].filter(s => s.reach === 'person'),
        s => s.kind,
      );
      return [...same]
        .filter(([, all]) => new Set(all.map(s => s.person)).size >= PEOPLE)
        .map(([, all]) => ({id: all.at(-1).id, ask: all.at(-1).ask, page: all.at(-1).page}));
    },
    approve(id) {
      const it = get(id);
      if (it.inside.length > 0) raise('This screen holds data of a person');
      it.reach = 'everyone';
    },
    /** What the decision model picks from: the ask that each screen was written for, and the data it needs. */
    choices: ({person, session}) =>
      [...screens.values()]
        .filter(
          s =>
            s.catalog === catalog &&
            !disliked(s, person) &&
            (s.reach === 'everyone' ||
              (s.person === person && (s.reach === 'person' || s.session === session))),
        )
        .map(({id, ask, needs}) => ({id, ask, needs})),
    /** A new version of the catalog. Screens for the old one aren't offered until `checked` says that they still work. */
    newCatalog: version => void (catalog = version),
    checked: id => void (get(id).catalog = catalog),
    page: id => get(id).page,
  };
}
