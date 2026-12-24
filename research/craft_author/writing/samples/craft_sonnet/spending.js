export async function handle({event, state}, host) {
  const month = event.arguments?.month ?? state.month ?? 'December';
  await host.__show({data: {loading: true}});
  const rows = await host.getSpending({month});
  const sorted = [...rows].sort((a, b) => b.amount - a.amount);
  const total = sorted.reduce((sum, r) => sum + r.amount, 0);
  return {
    state: {month},
    data: {
      loading: false,
      total,
      bars: sorted.map(r => ({label: r.category, value: r.amount})),
      lines: sorted.map(r => ({
        category: r.category,
        amount: r.amount,
        share: `${total ? Math.round((r.amount / total) * 100) : 0}%`,
      })),
    },
    sent: [],
  };
}
