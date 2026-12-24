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

// The screens that models write, and what must be true of each. `ask` is all that the model gets.
const has = (p, ...texts) => {
  // A line may be one text or several beside each other.
  const all = `${p.text()} | ${p.text().replaceAll(' | ', ' ')}`;
  for (const t of texts)
    if (!all.includes(t)) throw new Error(`"${t}" is not in: ${p.text().slice(0, 400)}`);
};
const lacks = (p, ...texts) => {
  for (const t of texts) if (p.text().includes(t)) throw new Error(`"${t}" should not show`);
};
const order = (p, ...texts) => {
  const at = texts.map(t => p.text().indexOf(t));
  if (at.includes(-1) || at.some((x, i) => i > 0 && x < at[i - 1]))
    throw new Error(`Not in this order: ${texts}`);
};
const same = (a, b, what) => {
  if (JSON.stringify(a) !== JSON.stringify(b))
    throw new Error(`${what}: ${JSON.stringify(a)}, not ${JSON.stringify(b)}`);
};
const is = (ok, what) => {
  if (!ok) throw new Error(what);
};

export const SCREENS = [
  {
    name: 'tip',
    ask: 'A tip splitter. Sliders labelled "Bill" (10 to 500, starts at 80) and "Tip" (0 to 30 percent, starts at 20). Buttons "-" and "+" change the number of people (starts at 4, never below 1). Show the number as "4 people" (and "1 person"), and what each person pays as currency.',
    async check(p) {
      has(p, '4 people', '$24.00');
      await p.tap('+');
      has(p, '5 people', '$19.20');
      await p.set('Bill', 100);
      has(p, '$24.00');
      for (let i = 0; i < 4; i++) await p.tap('-');
      has(p, '1 person', '$120.00');
      if (!p.disabled('-')) await p.tap('-');
      has(p, '1 person');
    },
  },
  {
    name: 'todo',
    ask: 'A to-do list. It starts with "Buy milk" (done) and "Call Sam" (not done). A text field "New task" and a button "Add", which clears the field and ignores empty text. Each task is a checkbox labelled with its text. A button "Clear done" removes the done ones. Show how many are left as "1 left".',
    async check(p) {
      has(p, '1 left');
      await p.set('New task', 'Pay rent');
      await p.tap('Add');
      has(p, '2 left', 'Pay rent');
      same(p.value('New task'), '', 'The field');
      await p.tap('Add');
      has(p, '2 left');
      await p.set('Pay rent', true);
      has(p, '1 left');
      await p.tap('Clear done');
      has(p, 'Call Sam');
      lacks(p, 'Pay rent', 'Buy milk');
    },
  },
  {
    name: 'flights',
    ask: 'Flight search. A text field "To" (starts as "Oslo") and a button "Search" that gets flights from the tool searchFlights({to}) => [{id, airline, price, stops}]. While it waits, the button says "Searching" and is disabled. Show each flight as a card with the airline as its title, the price as currency, and "Direct", "1 stop" or "2 stops". The cheapest comes first. A checkbox "Direct only" filters them. Tapping a card sends the event "book" with {id}. If a search finds nothing, show "No flights found".',
    tools: {
      searchFlights: ({to}) =>
        to === 'Nowhere'
          ? []
          : [
              {id: 'a', airline: 'Nordic', price: 320, stops: 0},
              {id: 'b', airline: 'Blue Air', price: 140, stops: 1},
              {id: 'c', airline: 'Swift', price: 210, stops: 2},
            ],
    },
    async check(p) {
      await p.tap('Search');
      has(p, '$140.00', '1 stop', 'Direct', '2 stops');
      order(p, 'Blue Air', 'Swift', 'Nordic');
      await p.set('Direct only', true);
      lacks(p, '$140.00', '$210.00');
      await p.tap('Nordic');
      same(p.sent, [['book', {id: 'a'}]], 'Sent');
      await p.set('To', 'Nowhere');
      await p.tap('Search');
      has(p, 'No flights found');
    },
  },
  {
    name: 'cart',
    ask: 'A shopping cart. It starts with Mug ($12, 2 of them), Poster ($20, 1) and Pen ($3, 4). Each item is a card with its name as title, buttons "Fewer" and "More", and its line total. At 0 the item goes away. A text field "Code" and a button "Apply": the code SAVE10 takes 10% off, and any other shows "Invalid code". Show "Subtotal", "Discount" (only if there is one) and "Total" with their amounts as currency. A button "Checkout" sends the event "checkout" with {total}. An empty cart shows "Your cart is empty".',
    async check(p) {
      has(p, '$24.00', '$56.00');
      await p.tap('More');
      has(p, '$36.00', '$68.00');
      await p.set('Code', 'NOPE');
      await p.tap('Apply');
      has(p, 'Invalid code');
      await p.set('Code', 'SAVE10');
      await p.tap('Apply');
      has(p, '$6.80', '$61.20');
      await p.tap('Checkout');
      same([p.sent[0]?.[0], Math.round(p.sent[0]?.[1].total * 100)], ['checkout', 6120], 'Sent');
      for (let i = 0; i < 20 && p.count('Fewer') > 0; i++) await p.tap('Fewer');
      has(p, 'Your cart is empty');
    },
  },
  {
    name: 'signup',
    ask: 'A sign-up form with text fields "Email" and "Password", and a checkbox "I agree to the terms". Under each field show its problem as the field\'s error, only once something is typed in it: "Enter a valid email" and "Use at least 8 characters". The button "Create account" is disabled until everything is right. It sends the event "signup" with {email}, and the screen then shows only "Check your inbox" and the email address.',
    async check(p) {
      same(p.error('Email'), '', 'Error before typing');
      is(p.disabled('Create account'), 'The button is not disabled');
      await p.set('Email', 'sam@');
      same(p.error('Email'), 'Enter a valid email', 'Error');
      await p.set('Email', 'sam@example.com');
      same(p.error('Email'), '', 'Error of a valid email');
      await p.set('Password', 'short');
      same(p.error('Password'), 'Use at least 8 characters', 'Error');
      await p.set('Password', 'long enough');
      await p.set('I agree', true);
      await p.tap('Create account');
      same(p.sent, [['signup', {email: 'sam@example.com'}]], 'Sent');
      has(p, 'Check your inbox', 'sam@example.com');
      lacks(p, 'Create account');
    },
  },
  {
    name: 'trip',
    ask: 'A day plan for a trip, with a choice between "Day 1" and "Day 2", of which one shows. Day 1 has 09:00 Louvre (museum) and 13:00 Le Marais (food). Day 2 has 10:00 Versailles (palace). Each stop is a card with the place as title, the time and the kind as a badge. Tapping a card shows or hides its note under it: "Book ahead", "Try falafel" and "Bring water".',
    async check(p) {
      has(p, '09:00', 'food');
      lacks(p, '10:00', 'Book ahead');
      await p.tap('Louvre');
      has(p, 'Book ahead');
      lacks(p, 'Try falafel');
      await p.tap('Louvre');
      lacks(p, 'Book ahead');
      await p.pick('Day 2');
      has(p, '10:00', 'palace');
      lacks(p, '09:00');
    },
  },
  {
    name: 'spending',
    ask: 'A spending overview. As soon as it opens, get the data from the tool getSpending({month}) => [{category, amount}], for the month "December". Show "Loading" until it is there. Then show the total as currency, and a line for each category with its amount and its share of the total as a whole percent, with the largest first. A choice "Month" with November and December gets the data again.',
    tools: {
      getSpending: ({month}) =>
        month === 'December'
          ? [
              {category: 'Food', amount: 300},
              {category: 'Rent', amount: 900},
              {category: 'Fun', amount: 300},
            ]
          : [
              {category: 'Food', amount: 100},
              {category: 'Rent', amount: 300},
            ],
    },
    async check(p) {
      has(p, '$1,500.00', '60%', '20%');
      lacks(p, 'Loading');
      order(p, 'Rent', 'Food');
      await p.pick('November');
      has(p, '$400.00', '75%');
    },
  },
  {
    name: 'quiz',
    ask: 'A quiz with three questions, one at a time: "Capital of France?" (Paris, Rome, Oslo), "2 + 3?" (4, 5, 6) and "Largest planet?" (Mars, Venus, Jupiter). The right ones are Paris, 5 and Jupiter. Each answer is a button. After a tap, show "Correct" or "Wrong" and a button "Next". Show a progress bar and "Question 1 of 3". At the end show "You got 2 of 3" and a button "Try again", which starts over.',
    async check(p) {
      has(p, 'Question 1 of 3', 'Capital of France?');
      await p.tap('Paris');
      has(p, 'Correct');
      await p.tap('Next');
      has(p, 'Question 2 of 3');
      await p.tap('6');
      has(p, 'Wrong');
      await p.tap('Next');
      await p.tap('Jupiter');
      await p.tap('Next');
      has(p, 'You got 2 of 3');
      await p.tap('Try again');
      has(p, 'Question 1 of 3');
    },
  },
  {
    name: 'compare',
    ask: 'Compare three phones: Pixel ($699, 128 GB, rating 4.5), Nova ($499, 256 GB, rating 4.1) and Edge ($899, 512 GB, rating 4.7). Each is a card with its name as title, price as currency, storage and rating. A choice "Sort by" with "Price", "Storage" and "Rating" sorts them: price from low to high, the others from high to low. It starts with Price. The one with the most GB per dollar has a badge "Best value".',
    async check(p) {
      order(p, 'Nova', 'Pixel', 'Edge');
      has(p, '$499.00', '256 GB', '4.5');
      order(p, 'Edge', 'Best value');
      same(p.text().split('Best value').length, 2, 'Best value badges, plus one');
      await p.pick('Rating');
      order(p, 'Edge', 'Pixel', 'Nova');
      await p.pick('Storage');
      order(p, 'Edge', 'Nova', 'Pixel');
    },
  },
  {
    name: 'loan',
    ask: 'A loan calculator with sliders "Amount" (1000 to 50000, starts at 10000), "Years" (1 to 10, starts at 5) and "Rate" (0 to 15 percent a year, starts at 6). Show the monthly payment, using the usual formula for equal monthly payments, as currency, and the total interest as currency. It must also be right at a rate of 0.',
    async check(p) {
      has(p, '$193.33', '$1,599.68');
      await p.set('Rate', 0);
      has(p, '$166.67', '$0.00');
      await p.set('Years', 1);
      has(p, '$833.33');
    },
  },
  {
    name: 'comments',
    ask: 'A comment thread. As it opens, get the comments from the tool getComments({}) => [{id, author, text, likes}]. Each shows the author, the text, and a button like "Like (3)" that adds one like, and can be used once for each comment. A text field "Comment" and a button "Post" call the tool postComment({text}) => {id, author, text, likes}, and put the new comment first. "Post" is disabled while the field is empty.',
    tools: {
      getComments: () => [
        {id: 1, author: 'Ana', text: 'Great trip', likes: 3},
        {id: 2, author: 'Bo', text: 'So jealous', likes: 0},
      ],
      postComment: ({text}) => ({id: 3, author: 'You', text, likes: 0}),
    },
    async check(p) {
      has(p, 'Ana', 'Great trip');
      await p.tap('Like (3)');
      has(p, 'Like (4)');
      if (!p.disabled('Like (4)')) await p.tap('Like (4)');
      has(p, 'Like (4)');
      is(p.disabled('Post'), 'Post is not disabled');
      await p.set('Comment', 'Nice');
      await p.tap('Post');
      order(p, 'Nice', 'Great trip');
    },
  },
  {
    name: 'settings',
    ask: 'Notification settings. A switch "Notifications" (on). Only while it is on, show switches "Email" (on) and "Sound" (off), and a slider "Volume" (0 to 10, starts at 5) that shows only while Sound is on. A button "Save" is disabled until something differs from what was saved last. It sends the event "save" with {notifications, email, sound, volume}, and "Saved" shows until the next change.',
    async check(p) {
      is(p.disabled('Save'), 'Save is not disabled');
      await p.set('Sound', true);
      await p.set('Volume', 8);
      await p.tap('Save');
      same(
        Object.entries(p.sent[0]?.[1] ?? {}).sort(),
        [
          ['email', true],
          ['notifications', true],
          ['sound', true],
          ['volume', 8],
        ],
        'Sent',
      );
      has(p, 'Saved');
      is(p.disabled('Save'), 'Save is not disabled after saving');
      await p.set('Notifications', false);
      lacks(p, 'Saved', 'Email');
    },
  },
  {
    name: 'weather',
    ask: 'Compare the weather today in two cities, side by side: Seattle (53°F, "Fog, then sun", low 38°F, rain 2%) and Portland (56°F, "Mostly sunny", low 39°F, rain 3%). Then the heading "Which city wins?" and the line "Portland, by three degrees and more sun".',
    async check(p) {
      has(p, 'Seattle', '53°F', 'Portland', '56°F', 'Mostly sunny', 'Which city wins?', 'more sun');
    },
  },
  {
    name: 'bagels',
    ask: 'Scale a bagel recipe. A slider "Bagels" from 1 to 12, starts at 7. The recipe for 3 bagels is 225 g bread flour, 135 g water and 6 g salt. Show each ingredient with its amount for the chosen number of bagels, in whole grams, like "525 g".',
    async check(p) {
      has(p, '525 g', '315 g', '14 g');
      await p.set('Bagels', 12);
      has(p, '900 g', '540 g', '24 g');
    },
  },
  {
    name: 'runs',
    ask: 'Eight five-kilometre runs: 28:10, 27:55, 27:40, 27:05, 26:50, 26:30, 26:05 and 25:40. A button for each, "Run 1" to "Run 8". Tapping one selects it, and it starts with Run 8. Show the selected run as "Run 8 · 25:40", and how much faster it was than the first run as "2:30 faster". For Run 1 show "First run" instead.',
    async check(p) {
      has(p, 'Run 8 · 25:40', '2:30 faster');
      await p.tap('Run 4');
      has(p, 'Run 4 · 27:05', '1:05 faster');
      lacks(p, '2:30 faster');
      await p.tap('Run 1');
      has(p, 'Run 1 · 28:10', 'First run');
    },
  },
  {
    name: 'sunset',
    ask: 'Where the sun sets through the year. A slider "Month" from 1 to 12, starts at 6. The bearing in degrees is 270 + 34 * sin(2π * (month - 3) / 12). Show it as a whole number like "304°", and the season line "North of west", "Due west" (exactly 270) or "South of west".',
    async check(p) {
      has(p, '304°', 'North of west');
      await p.set('Month', 12);
      has(p, '236°', 'South of west');
      await p.set('Month', 3);
      has(p, '270°', 'Due west');
    },
  },
  {
    name: 'rhythm',
    ask: 'Learn to clap 3 against 2. There are 6 steps. The left hand claps on steps 1 and 4, the right hand on 1, 3 and 5. Show "Step 1 of 6" and what to do: "Both", "Left", "Right" or "Rest". A button "Next pulse" goes to the next step, and from 6 back to 1. A button "Play" goes to the next step every 500 ms by itself, and is then called "Stop", which stops it.',
    async check(p) {
      has(p, 'Step 1 of 6', 'Both');
      await p.tap('Next pulse');
      has(p, 'Step 2 of 6', 'Rest');
      await p.tap('Play');
      await p.wait(1100);
      has(p, 'Step 4 of 6', 'Left');
      await p.wait(1500);
      has(p, 'Step 1 of 6');
      await p.tap('Stop');
      await p.wait(3000);
      has(p, 'Step 1 of 6');
    },
  },
  {
    name: 'split',
    ask: 'Split the costs of a trip between Ana, Bo and Cy. It starts with Hotel ($300, paid by Ana) and Dinner ($90, paid by Bo). Everyone shares each cost equally. Show each cost as a card with its name as title, its amount and who paid, and a button "Remove". To add one there are text fields "What" and "Amount", a choice "Paid by" and a button "Add", which clears the two fields. Under the heading "Settle up" show the payments that make everyone even, with as few as possible, like "Cy pays Ana $130.00". If there are none, show "All settled".',
    async check(p) {
      has(p, 'Cy pays Ana $130.00', 'Bo pays Ana $40.00');
      await p.set('What', 'Taxi');
      await p.set('Amount', '60');
      await p.pick('Cy');
      await p.tap('Add');
      has(p, 'Taxi', '$60.00', 'Cy pays Ana $90.00', 'Bo pays Ana $60.00');
      same(p.value('What'), '', 'The field');
      while (p.count('Remove') > 0) await p.tap('Remove');
      has(p, 'All settled');
    },
  },
];
