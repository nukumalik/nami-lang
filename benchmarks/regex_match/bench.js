const pattern = "[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\\.[a-zA-Z]{2,}";
const sample = "contact alice.smith@example.com or bob+dev@nami-lang.org, ignore bad@, ok: carol@sub.domain.io; end.";
let totalMatches = 0;
let totalLen = 0;
for (let i = 0; i < 5000; i++) {
  const re1 = new RegExp(pattern);
  if (re1.test(sample)) totalMatches++;
  const re2 = new RegExp(pattern, "g");
  const found = sample.match(re2) || [];
  for (const m of found) totalLen += m.length;
}
console.log(`${totalMatches} ${totalLen}`);
