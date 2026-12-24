const cents = x => Math.round(x * 100) / 100;

export async function handle({event, state}, host) {
  let items = state.items ?? [
    {id: 'mug', name: 'Mug', price: 12, quantity: 2},
    {id: 'poster', name: 'Poster', price: 20, quantity: 1},
    {id: 'pen', name: 'Pen', price: 3, quantity: 4},
  ];
  let saved = state.saved ?? false;
  let invalid = state.invalid ?? false;
  const args = event.arguments ?? {};
  if (args.do === 'change') {
    items = items
      .map(i => (i.id === args.id ? {...i, quantity: i.quantity + args.by} : i))
      .filter(i => i.quantity > 0);
  } else if (args.do === 'apply') {
    const ok = (args.code ?? '').trim() === 'SAVE10';
    saved = saved || ok;
    invalid = !ok;
  }
  const lines = items.map(i => ({...i, total: cents(i.price * i.quantity)}));
  const subtotal = cents(lines.reduce((sum, i) => sum + i.total, 0));
  const discount = saved ? cents(subtotal * 0.1) : 0;
  const data = {
    items: lines,
    empty: lines.length === 0,
    subtotal,
    discount,
    hasDiscount: discount > 0,
    total: cents(subtotal - discount),
  };
  if (invalid) data.codeError = 'Invalid code';
  return {state: {items, saved, invalid}, data, sent: []};
}
