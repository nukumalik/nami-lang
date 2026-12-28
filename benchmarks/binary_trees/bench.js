function makeTree(depth) {
  if (depth === 0) return { left: null, right: null };
  return { left: makeTree(depth - 1), right: makeTree(depth - 1) };
}

function checkTree(node) {
  if (node.left !== null && node.right !== null) {
    return 1 + checkTree(node.left) + checkTree(node.right);
  }
  return 1;
}

const minDepth = 4;
const maxDepth = 14;
let total = checkTree(makeTree(maxDepth + 1));
const longLived = makeTree(maxDepth);
for (let depth = minDepth; depth <= maxDepth; depth += 2) {
  const iterations = 1 << (maxDepth - depth + minDepth);
  let check = 0;
  for (let i = 0; i < iterations; i++) {
    check += checkTree(makeTree(depth));
  }
  total += check;
}
total += checkTree(longLived);
console.log(total);
