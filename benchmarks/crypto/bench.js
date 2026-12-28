const crypto = require("node:crypto");

const key = "nami-benchmark-secret-key-2026";
const msg = "payload:user=42;role=admin;ts=1766900000";
let hits = 0;
let last = "";

for (let i = 0; i < 20000; i++) {
  const h = crypto.createHash("sha256").update(msg).digest("hex");
  const mac = crypto.createHmac("sha256", key).update(h).digest("hex");
  if (mac.startsWith("0") || mac.startsWith("1") || mac.startsWith("a") || mac.startsWith("b")) {
    hits++;
  }
  last = mac;
}

console.log(`${hits} ${last.slice(0, 16)}`);
