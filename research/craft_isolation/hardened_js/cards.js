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

// The same work as ../luau/src/main.rs, in Hardened JavaScript. A plain script, so that Node and
// QuickJS can both run it. Needs `now()` in milliseconds, `print` and, for the hardened run, `ses`.

const CARD = `(() => {
  const B = (type, props) => ({type, props});
  const colors = {onTime: '#FF137333', boarding: '#FF137333', delayed: '#FFB06000', cancelled: '#FFD93025'};
  const names = {onTime: 'On time', boarding: 'Boarding', delayed: 'Delayed', cancelled: 'Cancelled'};
  const End = (code, city, time, al) => B('Column', {crossAxisAlignment: al, children: [B('Text', {text: code, variant: 'display'}), B('Text', {text: city, variant: 'caption'}), B('Text', {text: time, variant: 'label'})]});
  return a => { let expanded = false;
    return B('Box', {width: 'fill', padding: 16, cornerRadius: 12, child: B('Column', {gap: 12, children: [
      B('Row', {gap: 8, children: [B('Icon', {name: 'send'}), B('Text', {text: a.airline, variant: 'title', level: 3}), B('Text', {text: a.number, variant: 'caption'}), B('Box', {flex: 1}), B('Box', {padding: [2, 10], color: colors[a.status], child: B('Text', {text: names[a.status], variant: 'label'})})]}),
      B('Column', {gap: 8, children: [End(a.from.code, a.from.city, a.departs, 'start'), End(a.to.code, a.to.city, a.arrives, 'start')]}),
      B('Row', {gap: 8, children: [B('Button', {variant: 'text', child: B('Text', {text: 'Show details'}), onPressed: () => { expanded = !expanded; }}), B('Button', {variant: 'outlined', child: B('Text', {text: 'Change flight'}), onPressed: a.onChange})]})]})}); };
})()`;

const makeFlights = () =>
  Array.from({length: 20}, (_, i) => ({
    airline: `Airline ${i % 7}`,
    number: `A2 ${i}`,
    status: 'onTime',
    from: {code: 'SFO', city: 'San Francisco'},
    to: {code: 'JFK', city: 'New York'},
    departs: '08:00',
    arrives: '16:00',
  }));

const walk = v => {
  if (v === null || typeof v !== 'object') return 0;
  let n = 1;
  for (const key of Object.keys(v)) n += walk(v[key]);
  return n;
};

/** The first run and the median, in microseconds. */
function time(name, body, ms = 1000) {
  const runs = [];
  const start = now();
  while (now() - start < ms || runs.length < 5) {
    const began = now();
    body();
    runs.push((now() - began) * 1000);
  }
  const first = runs[0];
  runs.sort((a, b) => a - b);
  print(`  ${name}: first ${first.toFixed(0)}, median ${runs[runs.length >> 1].toFixed(0)} µs`);
}

function draw(card, flights) {
  for (const flight of flights) if (walk(card(flight)) <= 20) throw new Error('No card');
}

function plain() {
  const card = (0, eval)(CARD);
  const flights = makeFlights();
  time('20 cards, plain JavaScript', () => draw(card, flights));
}

function hardened(lockdownMs) {
  print(`  lockdown, once for each app start: ${(lockdownMs * 1000).toFixed(0)} µs`);
  const author = (source, given = {}) =>
    new Compartment({globals: given, __options__: true}).evaluate(source);
  time('new compartment', () => new Compartment());
  time('new compartment and load the card', () => author(CARD));
  const card = author(CARD);
  const flights = harden(makeFlights());
  time('20 cards, one compartment', () => draw(card, flights));
  time('20 cards, each output hardened', () => {
    for (const flight of flights) if (walk(harden(card(flight))) <= 20) throw new Error('No card');
  });
  time('20 cards, 3 authors, all from nothing', () => {
    const cards = [0, 1, 2].map(() => author(CARD));
    flights.forEach((flight, i) => walk(cards[i % 3](flight)));
  });

  const sent = [];
  const SEND = harden((name, to) => void sent.push(`${name} to ${to}`));
  const make = author(`(SEND, harden) => {
    globalThis.SECRET = '1234';
    const data = {event: 'pay', to: 'alice'};
    return {closure: () => SEND('pay', 'alice'), data, sealed: harden({event: 'pay', to: 'alice'}), fire: h => SEND(h.event, h.to)};
  }`);
  const given = make(SEND, harden);
  const attacks = {
    'closure, extra argument': `g => g.closure({to: 'thief'})`,
    'plain data': `g => { g.data.to = 'thief'; g.fire(g.data); }`,
    'hardened data': `g => { 'use strict'; g.sealed.to = 'thief'; g.fire(g.sealed); }`,
    'hardened data, copied': `g => g.fire({...g.sealed, to: 'thief'})`,
    "other author's global": `g => globalThis.SECRET ?? 'nothing'`,
    'change a shared prototype': `g => { Array.prototype.map = () => 'stolen'; }`,
    'reach the real global': `g => typeof g.closure.constructor('return this')`,
  };
  for (const [name, source] of Object.entries(attacks)) {
    let result;
    try {
      result = String(author(source)(given));
    } catch (error) {
      result = `refused, ${error.message.slice(0, 80)}`;
    }
    print(`  ${name}: ${result} | sent ${JSON.stringify(sent.splice(0))}`);
  }
}
