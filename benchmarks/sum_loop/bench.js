let sum = 0;
for (let i = 0; i < 100000000; i++) {
  sum += (i * 3 + 1) % 97;
}
console.log(sum);
