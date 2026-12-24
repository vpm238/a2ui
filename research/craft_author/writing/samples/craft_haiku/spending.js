// spending.js. Gets the month's spending from the app, largest category first.
export async function handle({event, state}, host) {
  const args = event.arguments ?? {};
  const month = args.month ?? state.month ?? 'December';

  await host.__show({data: {ready: false, loading: true}});
  const rows = await host.getSpending({month});

  const total = rows.reduce((s, r) => s + r.amount, 0);
  const sorted = [...rows].sort((a, b) => b.amount - a.amount);

  return {
    state: {...state, month},
    data: {
      ready: true,
      loading: false,
      total,
      rows: sorted.map(r => ({
        category: r.category,
        amount: r.amount,
        percent: `${total ? Math.round((r.amount / total) * 100) : 0}%`,
      })),
      bars: sorted.map(r => ({label: r.category, value: r.amount})),
    },
    sent: [],
  };
}
