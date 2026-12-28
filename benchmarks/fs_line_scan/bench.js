const fs = require("fs");
const content = fs.readFileSync("/tmp/nami_bench_lines.txt", "utf8");
const lines = content.split("\n");
let matched = 0;
let totalBytes = 0;
for (const line of lines) {
  if (line.length > 0) {
    totalBytes += line.length;
    if (line.includes("ERROR")) matched++;
  }
}
console.log(`${matched} ${totalBytes}`);
