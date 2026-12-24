// flights.js. A search asks the app for flights, sorted cheapest first.
export async function handle({event, state}, host) {
  let flights = state.flights ?? [];
  let searched = state.searched ?? false;
  const args = event.arguments ?? {};

  if (event.name === 'run' && args.do === 'search') {
    searched = true;
    await host.__show({data: {flights, loading: true, noResults: false}});
    const found = await host.searchFlights({to: args.to});
    flights = [...(found ?? [])].sort((a, b) => a.price - b.price);
  }

  return {
    state: {...state, flights, searched},
    data: {flights, loading: false, noResults: searched && flights.length === 0},
    sent: [],
  };
}
