use std::cell::RefCell;
use std::hint::black_box;
use std::rc::{Rc, Weak};

struct Node {
    id: i64,
    child: RefCell<Option<Rc<Node>>>,
    parent: RefCell<Weak<Node>>,
}

fn main() {
    let mut checksum: i64 = 0;
    for i in 0..1_000_000_i64 {
        let parent = black_box(Rc::new(Node {
            id: i,
            child: RefCell::new(None),
            parent: RefCell::new(Weak::new()),
        }));
        let child = black_box(Rc::new(Node {
            id: i + 1,
            child: RefCell::new(None),
            parent: RefCell::new(Rc::downgrade(&parent)),
        }));
        *parent.child.borrow_mut() = Some(Rc::clone(&child));
        if let Some(p) = child.parent.borrow().upgrade() {
            checksum += p.id;
        };
    }
    println!("{checksum}");
}
