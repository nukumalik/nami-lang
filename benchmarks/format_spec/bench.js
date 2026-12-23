const pi = 3.14159;
let last = "";
for (let i = 0; i < 100000; i++) {
  last = `${String(i).padStart(6, "0")}:${i.toString(16).padStart(4, "0")}:${pi.toFixed(2)}`;
}
console.log(last);
