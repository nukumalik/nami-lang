async function work(x) {
  return (x * 3 + 1) % 97;
}

async function main() {
  let sum = 0;
  for (let i = 0; i < 100000; i++) {
    sum += await work(i);
  }
  console.log(sum);
}

main();
