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

/** A Lynx app that shows Craft templates between components of its own. */

import {root, useState} from '@lynx-js/react';

import flight from '../../examples/flight_card/arguments.json';
import blocks from '../../examples/flight_card/blocks.json';
import travelSource from '../../examples/flight_card/travel.craft';
import uiSource from '../../examples/flight_card/ui.craft';
import {Craft, CraftEngine, lynxBlocks} from '../src/index.js';
import mainSource from './main.craft';

const statuses = ['delayed', 'boarding', 'onTime', 'cancelled'];
const flights = Array.from({length: 1000}, (_, id) => ({id, name: `Flight ${id}`}));

/** Made once, on the background thread, where native modules are. */
let shared;
function engine() {
  if (!shared) {
    shared = new CraftEngine();
    // Not awaited: what is opened later sees them, and a failure shows in the template's place.
    shared.setBuildingBlocks('core', blocks);
    for (const name of ['ui', 'travel', 'main']) shared.trustLibrary(name);
    shared.addLibrary('ui', uiSource);
    shared.addLibrary('travel', travelSource);
    shared.addLibrary('main', mainSource);
  }
  return shared;
}

function App() {
  const [step, setStep] = useState(0);
  const [width, setWidth] = useState(0);
  const [heard, setHeard] = useState('nothing yet');
  const show = (library, widget, props) => (
    <Craft
      open={() => engine().open(library, widget)}
      blocks={lynxBlocks}
      media={{width, height: 800}}
      onEvent={event => setHeard(`${event.name} ${JSON.stringify(event.arguments)}`)}
      onError={error => setHeard(`Error: ${error.message}`)}
      {...props}
    />
  );
  return (
    <scroll-view scroll-orientation="vertical" style={{width: '100%', height: '100%'}}>
      <view
        bindlayoutchange={event => setWidth(event.detail.width)}
        style={{display: 'flex', flexDirection: 'column', gap: '16px', padding: '16px'}}
      >
        <text id="next" bindtap={() => setStep(step + 1)} style={{color: '#0b57d0'}}>
          {`Lynx: the flight is ${statuses[step % 4]}. Tap for the next status.`}
        </text>
        <text id="heard">{`Lynx heard: ${heard}`}</text>
        {width > 0
          ? show('travel', 'FlightCard', {args: {...flight, status: statuses[step % 4]}})
          : null}
        {width > 0 ? show('main', 'Counter') : null}
        {width > 0 ? show('main', 'Greeting') : null}
        {width > 0 ? show('main', 'Flights', {data: {flights}}) : null}
      </view>
    </scroll-view>
  );
}

root.render(<App />);
