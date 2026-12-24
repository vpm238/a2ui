const questions = [
  {question: 'Capital of France?', options: ['Paris', 'Rome', 'Oslo'], right: 'Paris'},
  {question: '2 + 3?', options: ['4', '5', '6'], right: '5'},
  {question: 'Largest planet?', options: ['Mars', 'Venus', 'Jupiter'], right: 'Jupiter'},
];

export async function handle({event, state}, host) {
  let index = state.index ?? 0;
  let score = state.score ?? 0;
  let picked = state.picked ?? null;
  const args = event.arguments ?? {};
  if (args.do === 'answer' && picked === null && index < questions.length) {
    picked = args.answer;
    if (picked === questions[index].right) score++;
  } else if (args.do === 'next' && picked !== null) {
    index++;
    picked = null;
  } else if (args.do === 'restart') {
    index = 0;
    score = 0;
    picked = null;
  }
  const q = questions[index];
  const data = q
    ? {
        done: false,
        question: q.question,
        options: q.options,
        progress: (index + 1) / questions.length,
        position: `Question ${index + 1} of ${questions.length}`,
        answered: picked !== null,
        verdict: picked === q.right ? 'Correct' : 'Wrong',
      }
    : {done: true, result: `You got ${score} of ${questions.length}`};
  return {state: {index, score, picked}, data, sent: []};
}
