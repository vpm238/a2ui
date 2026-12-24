export async function handle({event, state}, host) {
  const {amount = 10000, years = 5, rate = 6} = event.arguments ?? {};
  const months = years * 12;
  const r = rate / 100 / 12;
  const monthly = r === 0 ? amount / months : (amount * r) / (1 - Math.pow(1 + r, -months));
  const interest = Math.max(0, Math.round((monthly * months - amount) * 100) / 100);
  return {state: {}, data: {monthly, interest}, sent: []};
}
