import re

pattern = r"[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}"
sample = "contact alice.smith@example.com or bob+dev@nami-lang.org, ignore bad@, ok: carol@sub.domain.io; end."
total_matches = 0
total_len = 0
for _ in range(5000):
    if re.search(pattern, sample):
        total_matches += 1
    for m in re.findall(pattern, sample):
        total_len += len(m)
print(f"{total_matches} {total_len}")
