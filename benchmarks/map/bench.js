const m = new Map();
const n = 200000;
for (let i = 0; i < n; i++) {
  m.set("k" + i, i);
}
let sum = 0;
for (let i = 0; i < n; i++) {
  const v = m.get("k" + i);
  if (v !== undefined) {
    sum += v;
  }
}
for (let i = 0; i < n; i += 2) {
  m.delete("k" + i);
}
console.log(`${sum} ${m.size}`);
