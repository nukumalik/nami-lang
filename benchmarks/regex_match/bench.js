const pattern = "[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\\.[a-zA-Z]{2,}";
const sample = "contact alice.smith@example.com or bob+dev@nami-lang.org, ignore bad@, ok: carol@sub.domain.io; end.";
const re1 = new RegExp(pattern);
const re2 = new RegExp(pattern, "g");
let totalMatches = 0;
let totalLen = 0;
for (let i = 0; i < 5000; i++) {
  if (re1.test(sample)) totalMatches++;
  const found = sample.match(re2) || [];
  for (const m of found) totalLen += m.length;
}
console.log(`${totalMatches} ${totalLen}`);
