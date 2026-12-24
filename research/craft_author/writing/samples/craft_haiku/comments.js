// comments.js. Loads the thread, adds a like once per comment, and posts new comments first.
function view(list, liked) {
  return list.map(c => ({
    ...c,
    likeLabel: `Like (${c.likes})`,
    liked: liked.includes(c.id),
  }));
}

export async function handle({event, state}, host) {
  let comments = state.comments ?? null;
  let liked = state.liked ?? [];
  const args = event.arguments ?? {};

  if (comments === null) {
    comments = await host.getComments({});
  }

  if (args.do === 'like' && !liked.includes(args.id)) {
    liked = [...liked, args.id];
    comments = comments.map(c => (c.id === args.id ? {...c, likes: c.likes + 1} : c));
  }

  if (args.do === 'post' && (args.text ?? '').trim()) {
    const created = await host.postComment({text: args.text.trim()});
    comments = [created, ...comments];
  }

  return {
    state: {...state, comments, liked, text: args.do === 'post' ? '' : state.text},
    data: {comments: view(comments, liked)},
    sent: [],
  };
}
