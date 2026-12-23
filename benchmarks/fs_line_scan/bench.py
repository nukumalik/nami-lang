with open("/tmp/nami_bench_lines.txt", "r", encoding="utf-8") as f:
    content = f.read()
matched = 0
total_bytes = 0
for line in content.split("\n"):
    if line:
        total_bytes += len(line)
        if "ERROR" in line:
            matched += 1
print(f"{matched} {total_bytes}")
