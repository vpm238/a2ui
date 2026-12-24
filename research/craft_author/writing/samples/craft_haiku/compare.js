// compare.js. Sorts the three phones and marks the most GB per dollar.
const PHONES = [
  {name: 'Pixel', price: 699, gb: 128, rating: 4.5},
  {name: 'Nova', price: 499, gb: 256, rating: 4.1},
  {name: 'Edge', price: 899, gb: 512, rating: 4.7},
];

const SORTS = {
  Price: (a, b) => a.price - b.price,
  Storage: (a, b) => b.gb - a.gb,
  Rating: (a, b) => b.rating - a.rating,
};

export async function handle({event, state}, host) {
  const args = event.arguments ?? {};
  const sort = args.by ?? state.sort ?? 'Price';
  const bestName = PHONES.reduce((a, b) => (b.gb / b.price > a.gb / a.price ? b : a)).name;
  const phones = [...PHONES].sort(SORTS[sort] ?? SORTS.Price).map(p => ({...p, best: p.name === bestName}));

  return {state: {...state, sort}, data: {phones}, sent: []};
}
