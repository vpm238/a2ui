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

// Written by a model or a third party, and sent at run time. `host` has only what the app granted.
export async function handle({event, state}, host) {
  let flights = state.flights ?? [];
  if (event.name === 'search') {
    flights = await host.searchFlights({to: event.arguments.city});
  }
  if (event.name === 'sort') {
    flights = [...flights].sort((a, b) => a.price - b.price);
  }
  const lowest = Math.min(...flights.map(flight => flight.price));
  return {
    state: {flights},
    data: {
      message:
        flights.length === 0 ? 'Nothing found' : `${flights.length} flights, from $${lowest}`,
      rows: flights.slice(0, 5).map(flight => ({
        title: `${flight.airline} ${flight.number}`,
        detail: `${flight.departs}, ${flight.stops === 0 ? 'direct' : `${flight.stops} stop`}`,
        price: `$${flight.price}`,
      })),
    },
  };
}
