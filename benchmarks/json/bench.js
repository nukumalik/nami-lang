const payload = '{"name":"Nami","version":2,"fast":true,"tags":["typed","arc","native"],"nested":{"a":10,"b":20,"c":30}}';
let checksum = 0;
let lastLen = 0;
for (let i = 0; i < 50000; i++) {
  const doc = JSON.parse(payload);
  checksum += doc.version + doc.nested.a + doc.nested.c + doc.tags.length;
  const out = JSON.stringify(doc);
  lastLen = out.length;
}
console.log(`${checksum} ${lastLen}`);
