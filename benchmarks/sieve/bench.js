const n = 1000000;
const isPrime = new Array(n + 1);
for (let i = 0; i <= n; i++) isPrime[i] = 1;
isPrime[0] = 0;
isPrime[1] = 0;
for (let p = 2; p * p <= n; p++) {
  if (isPrime[p] === 1) {
    for (let m = p * p; m <= n; m += p) {
      isPrime[m] = 0;
    }
  }
}
let count = 0;
let last = 0;
for (let i = 2; i <= n; i++) {
  if (isPrime[i] === 1) {
    count++;
    last = i;
  }
}
console.log(`${count} ${last}`);
