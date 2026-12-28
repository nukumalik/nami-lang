import hashlib
import hmac

key = b"nami-benchmark-secret-key-2026"
msg = b"payload:user=42;role=admin;ts=1766900000"
hits = 0
last = ""

for _ in range(20000):
    h = hashlib.sha256(msg).hexdigest()
    mac = hmac.new(key, h.encode("utf-8"), hashlib.sha256).hexdigest()
    if mac.startswith(("0", "1", "a", "b")):
        hits += 1
    last = mac

print(f"{hits} {last[:16]}")
