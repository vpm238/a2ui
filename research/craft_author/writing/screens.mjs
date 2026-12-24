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

/** Twelve screens, each with what the writer is told and a check that uses the screen. */

const has = (page, ...texts) => {
  for (const t of texts)
    if (!page.text().includes(t))
      throw new Error(
        `"${t}" is not shown. Shown: ${page.text().slice(0, 300)}. ${page.errors.join()}`,
      );
};
const lacks = (page, ...texts) => {
  for (const t of texts) if (page.text().includes(t)) throw new Error(`"${t}" is still shown`);
};
const same = (a, b, what) => {
  if (JSON.stringify(a) !== JSON.stringify(b))
    throw new Error(`${what}: ${JSON.stringify(a)}, not ${JSON.stringify(b)}`);
};
/** The texts in the order that they are shown. */
const order = (page, ...texts) => {
  const shown = page
    .all()
    .map(i => [i.props.title, i.props.children].filter(x => typeof x === 'string').join(' '))
    .join(' | ');
  const at = texts.map(t => shown.indexOf(t));
  if (at.includes(-1) || at.some((x, i) => i > 0 && x < at[i - 1]))
    throw new Error(`Not in the order ${texts.join(', ')}: ${shown.slice(0, 300)}`);
};

export const SCREENS = [
  {
    name: 'tip',
    ask: 'A tip splitter. Sliders labelled "Bill" (10 to 500, starts at 80) and "Tip" (0 to 30 percent, starts at 20). Buttons "-" and "+" change the number of people (starts at 4, never below 1). Show the number as "4 people" (and "1 person"), and what each person pays as currency.',
    async check(p) {
      has(p, '4 people', '$24.00');
      await p.click('+');
      has(p, '5 people', '$19.20');
      await p.change('Slider', 'Bill', 100);
      has(p, '$24.00');
      for (let i = 0; i < 4; i++) await p.click('-');
      has(p, '1 person', '$120.00');
      if (!p.find('Button', '-').props.disabled) await p.click('-');
      has(p, '1 person');
    },
  },
  {
    name: 'todo',
    ask: 'A to-do list. It starts with "Buy milk" (done) and "Call Sam" (not done). A text field "New task" and a button "Add", which clears the field and ignores empty text. Each task is a checkbox labelled with its text. A button "Clear done" removes the done ones. Show how many are left as "1 left".',
    async check(p) {
      has(p, '1 left');
      await p.change('TextField', 'New task', 'Pay rent');
      await p.click('Add');
      has(p, '2 left');
      same(p.find('TextField', 'New task').props.value ?? '', '', 'The field');
      await p.change('Checkbox', 'Pay rent', true);
      has(p, '1 left');
      await p.click('Clear done');
      same(
        p
          .all()
          .filter(i => i.type === 'Checkbox')
          .map(i => i.props.label),
        ['Call Sam'],
        'Tasks',
      );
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
      await p.click('Search');
      has(p, '$140.00', '1 stop', 'Direct', '2 stops');
      order(p, 'Blue Air', 'Swift', 'Nordic');
      await p.change('Checkbox', 'Direct only', true);
      lacks(p, '$140.00', '$210.00');
      await p.click('Nordic', 'Card');
      same(p.sent, [['book', {id: 'a'}]], 'Sent');
      await p.change('TextField', 'To', 'Nowhere');
      await p.click('Search');
      has(p, 'No flights found');
    },
  },
  {
    name: 'cart',
    ask: 'A shopping cart. It starts with Mug ($12, 2 of them), Poster ($20, 1) and Pen ($3, 4). Each item is a card with its name as title, buttons "Fewer" and "More", and its line total. At 0 the item goes away. A text field "Code" and a button "Apply": the code SAVE10 takes 10% off, and any other shows "Invalid code". Show "Subtotal", "Discount" (only if there is one) and "Total" with their amounts as currency. A button "Checkout" sends the event "checkout" with {total}. An empty cart shows "Your cart is empty".',
    async check(p) {
      has(p, '$24.00', '$56.00');
      const buttons = name => p.all().filter(i => i.type === 'Button' && i.props.children === name);
      buttons('More')[0].props.onClick({});
      await p.wait();
      has(p, '$36.00', '$68.00');
      await p.change('TextField', 'Code', 'NOPE');
      await p.click('Apply');
      has(p, 'Invalid code');
      await p.change('TextField', 'Code', 'SAVE10');
      await p.click('Apply');
      has(p, '$6.80', '$61.20');
      await p.click('Checkout');
      same([p.sent[0]?.[0], Math.round(p.sent[0]?.[1].total * 100)], ['checkout', 6120], 'Sent');
      for (let i = 0; i < 20 && buttons('Fewer').length > 0; i++) {
        buttons('Fewer')[0].props.onClick({});
        await p.wait();
      }
      has(p, 'Your cart is empty');
    },
  },
  {
    name: 'signup',
    ask: 'A sign-up form with text fields "Email" and "Password", and a checkbox "I agree to the terms". Under each field show its problem as the field\'s error, only once something is typed in it: "Enter a valid email" and "Use at least 8 characters". The button "Create account" is disabled until everything is right. It sends the event "signup" with {email}, and the screen then shows only "Check your inbox" and the email address.',
    async check(p) {
      if (p.find('TextField', 'Email').props.error)
        throw new Error('It shows an error before typing');
      if (!p.find('Button', 'Create account').props.disabled)
        throw new Error('The button is not disabled');
      await p.change('TextField', 'Email', 'sam@');
      same(p.find('TextField', 'Email').props.error, 'Enter a valid email', 'Error');
      await p.change('TextField', 'Email', 'sam@example.com');
      if (p.find('TextField', 'Email').props.error) throw new Error('A valid email has an error');
      await p.change('TextField', 'Password', 'short');
      same(p.find('TextField', 'Password').props.error, 'Use at least 8 characters', 'Error');
      await p.change('TextField', 'Password', 'long enough');
      await p.change('Checkbox', 'I agree to the terms', true);
      if (p.find('Button', 'Create account').props.disabled)
        throw new Error('The button is still disabled');
      await p.click('Create account');
      same(p.sent, [['signup', {email: 'sam@example.com'}]], 'Sent');
      has(p, 'Check your inbox', 'sam@example.com');
    },
  },
  {
    name: 'trip',
    ask: 'A day plan for a trip, in tabs. The tabs are "Day 1" and "Day 2". Day 1 has 09:00 Louvre (museum) and 13:00 Le Marais (food). Day 2 has 10:00 Versailles (palace). Each stop is a card with the place as title, the time and the kind as a badge. Tapping a card shows or hides its note under it: "Book ahead", "Try falafel" and "Bring water".',
    async check(p) {
      has(p, '09:00', 'food');
      lacks(p, '10:00', 'Book ahead');
      await p.click('Louvre', 'Card');
      has(p, 'Book ahead');
      lacks(p, 'Try falafel');
      await p.click('Louvre', 'Card');
      lacks(p, 'Book ahead');
      const tabs = p.all().find(i => i.type === 'Tabs');
      const option = tabs.props.options
        .map(o => (typeof o === 'object' ? o : {label: o, value: o}))
        .find(o => o.label === 'Day 2');
      tabs.props.onChange({value: option.value});
      await p.wait();
      has(p, '10:00', 'palace');
      lacks(p, '09:00');
    },
  },
  {
    name: 'spending',
    ask: 'A spending overview. As soon as it opens, get the data from the tool getSpending({month}) => [{category, amount}], for the month "December". Show "Loading" until it is there. Then show the total as currency, a bar chart of the categories, and a line for each category with its amount and its share of the total as a whole percent, with the largest first. A select "Month" with November and December gets the data again.',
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
      same(p.all().find(i => i.type === 'BarChart').props.data.length, 3, 'Bars');
      await p.change('Select', 'Month', 'November');
      has(p, '$400.00', '75%');
    },
  },
  {
    name: 'quiz',
    ask: 'A quiz with three questions, one at a time: "Capital of France?" (Paris, Rome, Oslo), "2 + 3?" (4, 5, 6) and "Largest planet?" (Mars, Venus, Jupiter). The right ones are Paris, 5 and Jupiter. Each answer is a button. After a tap, show "Correct" or "Wrong" and a button "Next". Show a progress bar and "Question 1 of 3". At the end show "You got 2 of 3" and a button "Try again", which starts over.',
    async check(p) {
      has(p, 'Question 1 of 3', 'Capital of France?');
      await p.click('Paris');
      has(p, 'Correct');
      await p.click('Next');
      has(p, 'Question 2 of 3');
      await p.click('6');
      has(p, 'Wrong');
      await p.click('Next');
      await p.click('Jupiter');
      await p.click('Next');
      has(p, 'You got 2 of 3');
      await p.click('Try again');
      has(p, 'Question 1 of 3');
    },
  },
  {
    name: 'compare',
    ask: 'Compare three phones: Pixel ($699, 128 GB, rating 4.5), Nova ($499, 256 GB, rating 4.1) and Edge ($899, 512 GB, rating 4.7). Each is a card with its name as title, price as currency, storage and rating. A select "Sort by" with "Price", "Storage" and "Rating" sorts them: price from low to high, the others from high to low. It starts with Price. The one with the most GB per dollar has a badge "Best value".',
    async check(p) {
      order(p, 'Nova', 'Pixel', 'Edge');
      has(p, '$499.00', '256 GB', '4.5');
      same(
        p.all().filter(i => i.type === 'Badge' && i.props.children === 'Best value').length,
        1,
        'Best value badges',
      );
      order(p, 'Edge', 'Best value');
      const select = p.find('Select', 'Sort by');
      const value = label =>
        select.props.options
          .map(o => (typeof o === 'object' ? o : {label: o, value: o}))
          .find(o => o.label === label).value;
      await p.change('Select', 'Sort by', value('Rating'));
      order(p, 'Edge', 'Pixel', 'Nova');
      await p.change('Select', 'Sort by', value('Storage'));
      order(p, 'Edge', 'Nova', 'Pixel');
    },
  },
  {
    name: 'loan',
    ask: 'A loan calculator with sliders "Amount" (1000 to 50000, starts at 10000), "Years" (1 to 10, starts at 5) and "Rate" (0 to 15 percent a year, starts at 6). Show the monthly payment, using the usual formula for equal monthly payments, as currency, and the total interest as currency. It must also be right at a rate of 0.',
    async check(p) {
      has(p, '$193.33', '$1,599.68');
      await p.change('Slider', 'Rate', 0);
      has(p, '$166.67', '$0.00');
      await p.change('Slider', 'Years', 1);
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
      await p.click('Like (3)');
      const liked = p.find('Button', 'Like (4)');
      if (!liked.props.disabled) {
        await p.click('Like (4)');
        p.find('Button', 'Like (4)');
      }
      if (!p.find('Button', 'Post').props.disabled) throw new Error('Post is not disabled');
      await p.change('TextField', 'Comment', 'Nice');
      await p.click('Post');
      order(p, 'Nice', 'Great trip');
    },
  },
  {
    name: 'settings',
    ask: 'Notification settings. A switch "Notifications" (on). Only while it is on, show switches "Email" (on) and "Sound" (off), and a slider "Volume" (0 to 10, starts at 5) that shows only while Sound is on. A button "Save" is disabled until something differs from what was saved last. It sends the event "save" with {notifications, email, sound, volume}, and "Saved" shows until the next change.',
    async check(p) {
      if (!p.find('Button', 'Save').props.disabled) throw new Error('Save is not disabled');
      await p.change('Switch', 'Sound', true);
      await p.change('Slider', 'Volume', 8);
      await p.click('Save');
      same(p.sent, [['save', {notifications: true, email: true, sound: true, volume: 8}]], 'Sent');
      has(p, 'Saved');
      if (!p.find('Button', 'Save').props.disabled)
        throw new Error('Save is not disabled after saving');
      await p.change('Switch', 'Notifications', false);
      lacks(p, 'Saved');
      if (p.all().some(i => i.type === 'Slider' || i.props.label === 'Email'))
        throw new Error('The other settings still show');
    },
  },
];
