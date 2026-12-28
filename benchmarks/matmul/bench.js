const n = 200;
const sz = n * n;
const a = new Float64Array(sz);
const b = new Float64Array(sz);
const c = new Float64Array(sz);
for (let i = 0; i < n; i++) {
  for (let j = 0; j < n; j++) {
    a[i * n + j] = ((i * 17 + j * 31) % 100) / 100.0;
    b[i * n + j] = ((i * 29 + j * 13) % 100) / 100.0;
  }
}
for (let i = 0; i < n; i++) {
  const rowA = i * n;
  for (let k = 0; k < n; k++) {
    const aik = a[rowA + k];
    const rowB = k * n;
    for (let j = 0; j < n; j++) {
      c[rowA + j] += aik * b[rowB + j];
    }
  }
}
let sum = 0.0;
for (let i = 0; i < sz; i++) {
  sum += c[i];
}
console.log(sum.toFixed(4));
