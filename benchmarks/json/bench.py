import json

payload = '{"name":"Nami","version":2,"fast":true,"tags":["typed","arc","native"],"nested":{"a":10,"b":20,"c":30}}'
checksum = 0
last_len = 0
for _ in range(50_000):
    doc = json.loads(payload)
    checksum += doc["version"] + doc["nested"]["a"] + doc["nested"]["c"] + len(doc["tags"])
    out = json.dumps(doc, separators=(",", ":"))
    last_len = len(out)
print(f"{checksum} {last_len}")
