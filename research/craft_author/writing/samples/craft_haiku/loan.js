// loan.js. Equal monthly payments, with the rate 0 case handled as a plain split.
export async function handle({event, state}, host) {
  const args = event.arguments ?? {};
  const amount = Number(args.amount ?? state.amount ?? 10000);
  const years = Number(args.years ?? state.years ?? 5);
  const rate = Number(args.rate ?? state.rate ?? 6);

  const n = years * 12;
  const r = rate / 100 / 12;
  const exact = r === 0 ? amount / n : (amount * r) / (1 - Math.pow(1 + r, -n));
  const payment = Math.round(exact * 100) / 100;
  const interest = Math.round((exact * n - amount) * 100) / 100;

  return {
    state: {...state, amount, years, rate},
    data: {payment, interest: Math.max(0, interest)},
    sent: [],
  };
}
