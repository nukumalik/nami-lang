struct TreeNode {
    left: Option<Box<TreeNode>>,
    right: Option<Box<TreeNode>>,
}

fn make_tree(depth: i64) -> TreeNode {
    if depth == 0 {
        TreeNode { left: None, right: None }
    } else {
        TreeNode {
            left: Some(Box::new(make_tree(depth - 1))),
            right: Some(Box::new(make_tree(depth - 1))),
        }
    }
}

fn check_tree(node: &TreeNode) -> i64 {
    if let (Some(l), Some(r)) = (&node.left, &node.right) {
        1 + check_tree(l) + check_tree(r)
    } else {
        1
    }
}

fn main() {
    let min_depth: i64 = 4;
    let max_depth: i64 = 14;
    let stretch_depth = max_depth + 1;
    let mut total = check_tree(&make_tree(stretch_depth));
    let long_lived = make_tree(max_depth);
    let mut depth = min_depth;
    while depth <= max_depth {
        let shift = max_depth - depth + min_depth;
        let iterations = 1_i64 << shift;
        let mut check = 0_i64;
        for _ in 0..iterations {
            check += check_tree(&make_tree(depth));
        }
        total += check;
        depth += 2;
    }
    total += check_tree(&long_lived);
    println!("{total}");
}
