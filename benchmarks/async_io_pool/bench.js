const fs = require("fs/promises");

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function main() {
  const path = "/tmp/nami_bench_io.txt";
  const sleeps = [sleep(15), sleep(15), sleep(15), sleep(15)];
  const reads = [
    fs.readFile(path, "utf8"),
    fs.readFile(path, "utf8"),
    fs.readFile(path, "utf8"),
    fs.readFile(path, "utf8"),
  ];
  let cpu = 0;
  for (let i = 0; i < 2000000; i++) {
    cpu += (i * 3 + 1) % 97;
  }
  await Promise.all(sleeps);
  const data = await Promise.all(reads);
  const totalBytes = data.reduce((acc, s) => acc + s.length, 0);
  console.log(`${totalBytes} ${cpu}`);
}

main();
