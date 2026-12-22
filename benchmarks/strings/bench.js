function makeGreeting(name, n) {
  let msg = `Hello, ${name} #${n}`;
  msg = `${msg}!`;
  return msg;
}

let last = "";
for (let i = 0; i < 200000; i++) {
  const g = makeGreeting("Nami", i);
  const copy = g;
  last = copy;
}
console.log(last);
