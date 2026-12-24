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

import acmeExtras from './parts/acme_extras.page?raw';
import bankCards from './parts/bank_cards.page?raw';
import checkout from './screens/checkout.page?raw';
import flight from './screens/flight.a2ui?raw';
import flightMessages from './screens/flight.json';
import hotel from './screens/hotel.a2ui?raw';
import hotelMessages from './screens/hotel.json';
import route from './screens/route.a2ui?raw';
import routeMessages from './screens/route.json';
import seats from './screens/seats.page?raw';
import split from './screens/split.page?raw';

/** What the app knows. The model never sees it: a screen gets it from a tool, on the device. */
const COSTS = [
  {id: 1, what: 'Hotel deposit', amount: 300, by: 'Ana'},
  {id: 2, what: 'Dinner', amount: 90, by: 'Bo'},
];
const TAKEN = '14A 14C 14E 15B 15F 16C 16D 17A 18D 18E'.split(' ');
const PRICES = {14: 38, 15: 31, 16: 27, 17: 24, 18: 22, 19: 29};
export const SEATS = Object.entries(PRICES).flatMap(([row, price]) =>
  [...'ABCDEF'].map(letter => ({
    id: `${row}${letter}`,
    row: +row,
    letter,
    price: price + (letter === 'A' || letter === 'F' ? 4 : 0),
    taken: TAKEN.includes(`${row}${letter}`),
  })),
);
const FLIGHT = {number: 'NA 214', from: 'Newark', to: 'Lisbon', leaves: '23:15', lands: '11:20', gate: 'C71', late: 25}; // prettier-ignore
const later = (ms, value) =>
  new Promise(resolve => setTimeout(resolve, ms, structuredClone(value)));
const EXTRAS = [
  {id: 'bag', name: 'Extra bag', price: 40},
  {id: 'lounge', name: 'Lounge visit', price: 35},
];
const CARDS = [
  {id: 'debit', name: 'Blue Debit', number: '4111 0000 0000 1234', limit: 38},
  {id: 'credit', name: 'Green Credit', number: '4111 0000 0000 9876', limit: 900},
];
export const TOOLS = {
  getCosts: {private: true, run: () => later(350, COSTS)},
  getSeats: () => later(350, SEATS),
  getExtras: () => later(350, EXTRAS),
  getCards: {private: true, run: () => later(350, CARDS)},
};
/** Components that other companies wrote as pages. Each gets the properties on its list, and no more. */
export const PARTS = {
  AcmeExtras: {
    author: 'Acme',
    properties: ['extras', 'picked'],
    event: 'pick',
    value: 'picked',
    page: acmeExtras,
  },
  BankCards: {
    author: 'Northbank',
    properties: ['cards', 'picked'],
    event: 'pick',
    value: 'picked',
    page: bankCards,
  },
};

const money = n => n.toLocaleString('en-US', {style: 'currency', currency: 'USD'});
/** What the app shows before it does something with consequences. It works out amounts itself. */
export const CONFIRM = {
  book: ({nights, people}) => [
    `Book ${nights} nights for ${people}?`,
    `${money(180 * nights)} in total`,
  ],
  reserve: ({seats}) => [
    `Reserve ${[].concat(seats).join(', ')}?`,
    `${money(SEATS.filter(s => [].concat(seats).includes(s.id)).reduce((sum, s) => sum + s.price, 0))} in total`,
  ],
  requestPayments: ({payments}) => [
    'Send these requests?',
    []
      .concat(payments)
      .map(p => `${p.from}: ${money(+p.amount)} to ${p.to}`)
      .join('. '),
  ],
  pay: ({extra, card}) => {
    const [e, c] = [EXTRAS.find(e => e.id === extra), CARDS.find(c => c.id === card)];
    if (!e || !c) return ['The app knows no such extra or card', 'Nothing will be paid'];
    return [
      `Pay for ${e.name}?`,
      `${money(e.price * (c.name.includes('Credit') ? 1.03 : 1))} with ${c.name}`,
    ];
  },
  showOtherFlights: () => ['This goes to the agent', 'It would answer with another screen'],
};

/** The recorded answers are from a small model, one try. The screens are from a mid-size model, one try each. */
export const REQUESTS = [
  {
    id: 'flight',
    ask: 'Is our flight to Lisbon on time?',
    level: 'template',
    odds: {template: 0.8, express: 0.1, code: 0.1},
    pick: 'flight_status, 80%',
    source: flight,
    label: 'A template that the app’s team wrote ahead of time',
    messages: [
      ...flightMessages.messages,
      {version: '1.0', updateDataModel: {surfaceId: 'screen', path: '/flight', value: FLIGHT}},
    ],
  },
  {
    id: 'hotel',
    ask: 'The hotel is $180 a night. What does it cost each of us, for different numbers of nights and people?',
    level: 'express',
    odds: {template: 0.05, express: 0.85, code: 0.1},
    source: hotel,
    label: 'A2UI Express, written by the model',
    messages: hotelMessages.messages,
  },
  {
    id: 'split',
    ask: 'Split what we have spent on the trip so far, so that everyone is even. I may add more costs.',
    level: 'code',
    odds: {template: 0.02, express: 0.18, code: 0.8},
    source: split,
    label: 'Code mode, written by the model',
    page: split,
  },
  {
    id: 'seats',
    ask: 'Pick seats together for us on the flight, as cheap as possible.',
    level: 'code',
    odds: {template: 0.05, express: 0.2, code: 0.75},
    source: seats,
    label: 'Code mode, written by the model',
    page: seats,
  },
  {
    id: 'checkout',
    ask: 'Add something extra to our flight and pay for it with one of my cards.',
    level: 'code',
    source: checkout,
    label: 'Code mode with components of two companies, written by the model',
    page: checkout,
  },
  {
    id: 'route',
    ask: 'Show our route on a globe that I can turn.',
    level: 'express',
    source: route,
    label: 'A2UI Express with a Frame, written by the model',
    messages: routeMessages.messages,
  },
];
