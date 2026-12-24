// todo.js. Starts with two tasks; add, toggle and clear run here.
const START = [
  {id: 1, text: 'Buy milk', done: true},
  {id: 2, text: 'Call Sam', done: false},
];

export async function handle({event, state}, host) {
  let tasks = state.tasks ?? START;
  let nextId = state.nextId ?? 3;
  let draft = state.draft ?? '';
  const args = event.arguments ?? {};

  if (args.do === 'add') {
    const text = (args.text ?? '').trim();
    if (text) {
      tasks = [...tasks, {id: nextId, text, done: false}];
      nextId += 1;
    }
    draft = '';
  } else if (args.do === 'toggle') {
    tasks = tasks.map(t => (t.id === args.id ? {...t, done: !t.done} : t));
  } else if (args.do === 'clear') {
    tasks = tasks.filter(t => !t.done);
  }

  return {
    state: {...state, tasks, nextId, draft},
    data: {tasks, left: tasks.filter(t => !t.done).length},
    sent: [],
  };
}
