const phones = [
  {name: 'Pixel', price: 699, storage: 128, rating: 4.5},
  {name: 'Nova', price: 499, storage: 256, rating: 4.1},
  {name: 'Edge', price: 899, storage: 512, rating: 4.7},
];

export async function handle({event, state}, host) {
  const by = event.arguments?.by ?? state.by ?? 'Price';
  const order = {
    Price: (a, b) => a.price - b.price,
    Storage: (a, b) => b.storage - a.storage,
    Rating: (a, b) => b.rating - a.rating,
  }[by];
  const best = Math.max(...phones.map(p => p.storage / p.price));
  const sorted = [...phones].sort(order).map(p => ({...p, best: p.storage / p.price === best}));
  return {state: {by}, data: {phones: sorted}, sent: []};
}
