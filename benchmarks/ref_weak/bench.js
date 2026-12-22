let checksum = 0;
for (let i = 0; i < 1000000; i++) {
  const parent = { id: i, child: null, parent: null };
  const child = { id: i + 1, child: null, parent: new WeakRef(parent) };
  parent.child = child;
  const p = child.parent.deref();
  if (p !== undefined) {
    checksum += p.id;
  }
}
console.log(checksum);
