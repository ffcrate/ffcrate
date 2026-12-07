// A worker samples the UI heartbeat even when the document cannot run JavaScript.
let last;
let reported = false;
let session = 0;
self.onmessage = ({data}) => {
  session = data.session;
  last = data.active ? performance.now() : undefined;
  reported = false;
};
setInterval(() => {
  if (last === undefined || reported) return;
  const elapsed = performance.now() - last;
  if (elapsed < 250) return;
  reported = true;
  self.postMessage({session, elapsed});
}, 60);
