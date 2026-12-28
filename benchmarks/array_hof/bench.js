const nums = [];
const n = 500000;
for (let i = 0; i < n; i++) {
  nums.push(i);
}
const evens = nums.filter((x) => x % 2 === 0);
const scaled = evens.map((x) => x * 3 + 1);
let sum = 0;
for (const v of scaled) {
  sum += v;
}
console.log(sum);
