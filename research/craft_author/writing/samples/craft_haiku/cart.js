// cart.js. Quantities, the SAVE10 code and the totals are computed here.
const START = [
  {id: 1, name: 'Mug', price: 12, qty: 2},
  {id: 2, name: 'Poster', price: 20, qty: 1},
  {id: 3, name: 'Pen', price: 3, qty: 4},
];

export async function handle({event, state}, host) {
  let items = state.items ?? START;
  let discountRate = state.discountRate ?? 0;
  let invalidCode = false;
  const args = event.arguments ?? {};

  if (args.do === 'fewer') {
    items = items.map(i => (i.id === args.id ? {...i, qty: i.qty - 1} : i)).filter(i => i.qty > 0);
  } else if (args.do === 'more') {
    items = items.map(i => (i.id === args.id ? {...i, qty: i.qty + 1} : i));
  } else if (args.do === 'apply') {
    const code = (args.code ?? '').trim().toUpperCase();
    if (code === 'SAVE10') {
      discountRate = 0.1;
    } else {
      invalidCode = true;
    }
  }

  const lines = items.map(i => ({...i, total: i.price * i.qty}));
  const subtotal = Math.round(lines.reduce((s, i) => s + i.total, 0) * 100) / 100;
  const discount = Math.round(subtotal * discountRate * 100) / 100;
  const total = Math.round((subtotal - discount) * 100) / 100;

  return {
    state: {...state, items, discountRate},
    data: {
      items: lines,
      empty: lines.length === 0,
      subtotal,
      discount,
      hasDiscount: discount > 0,
      total,
      invalidCode,
    },
    sent: [],
  };
}
