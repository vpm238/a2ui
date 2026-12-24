export async function handle({event, state}, host) {
  let comments = state.comments ?? [];
  const args = event.arguments ?? {};
  if (event.name === 'start') {
    comments = await host.getComments({});
  } else if (args.do === 'like') {
    comments = comments.map(c =>
      c.id === args.id && !c.liked ? {...c, likes: c.likes + 1, liked: true} : c,
    );
  } else if (args.do === 'post') {
    const text = (args.text ?? '').trim();
    if (text) {
      const posted = await host.postComment({text});
      comments = [posted, ...comments];
    }
  }
  const shown = comments.map(c => ({...c, liked: !!c.liked, likeLabel: `Like (${c.likes})`}));
  return {state: {comments}, data: {comments: shown}, sent: []};
}
