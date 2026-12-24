export async function handle({event, state}, host) {
  let tasks = state.tasks ?? [
    {id: 1, text: 'Buy milk', done: true},
    {id: 2, text: 'Call Sam', done: false},
  ];
  let nextId = state.nextId ?? 3;
  const args = event.arguments ?? {};
  if (args.do === 'add') {
    const text = (args.text ?? '').trim();
    if (text) tasks = [...tasks, {id: nextId++, text, done: false}];
  } else if (args.do === 'toggle') {
    tasks = tasks.map(t => (t.id === args.id ? {...t, done: args.value} : t));
  } else if (args.do === 'clear') {
    tasks = tasks.filter(t => !t.done);
  }
  const left = `${tasks.filter(t => !t.done).length} left`;
  return {state: {tasks, nextId}, data: {tasks, left}, sent: []};
}
