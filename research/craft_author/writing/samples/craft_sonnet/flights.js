const stopsText = n => (n === 0 ? 'Direct' : n === 1 ? '1 stop' : `${n} stops`);

export async function handle({event, state}, host) {
  let flights = state.flights ?? [];
  let empty = false;
  if (event.arguments?.do === 'search') {
    await host.__show({data: {flights, loading: true, empty: false}});
    const found = await host.searchFlights({to: event.arguments.to});
    flights = [...found]
      .sort((a, b) => a.price - b.price)
      .map(f => ({...f, stopsText: stopsText(f.stops)}));
    empty = flights.length === 0;
  }
  return {state: {flights}, data: {flights, loading: false, empty}, sent: []};
}
