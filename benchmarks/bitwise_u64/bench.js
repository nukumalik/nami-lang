const MASK64 = 0xffffffffffffffffn;
let h = 14695981039346656037n;
const prime = 1099511628211n;
const mask = 0xffn;

for (let i = 0n; i < 5000000n; i++) {
  const b = (i * 131n + 17n) & mask;
  h = ((h ^ b) * prime) & MASK64;
  h = h ^ (h >> 32n);
}

console.log(h.toString(16).padStart(16, "0"));
