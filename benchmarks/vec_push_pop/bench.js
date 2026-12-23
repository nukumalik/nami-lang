let checksum = 0;
for (let round = 0; round < 3; round++) {
  const nums = [];
  for (let i = 0; i < 200000; i++) {
    nums.push(i + round);
  }
  while (nums.length > 0) {
    const v = nums.pop();
    checksum += v % 97;
  }
}
const strs = [];
for (let i = 0; i < 50000; i++) {
  strs.push(`item_${i}`);
}
while (strs.length > 0) {
  const s = strs.pop();
  checksum += s.length;
}
console.log(checksum);
