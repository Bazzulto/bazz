use super::*;
use crate::value::Value;

/// A cell that holds `inner`, or `null`: the smallest object that points
/// at another.
fn cell(inner: Option<Handle>) -> Object {
    Object::Cell(inner.map_or(Value::Null, Value::Object))
}

fn string(text: &str) -> Object {
    Object::String(text.to_string())
}

/// Points the cell `from` at `to`.
fn link(heap: &mut Heap, from: Handle, to: Handle) {
    if let Object::Cell(inner) = heap.get_mut(from) {
        *inner = Value::Object(to);
    }
}

#[test]
fn reachable_objects_survive_and_the_rest_is_freed() {
    let mut heap = Heap::new();
    let root = heap.allocate(cell(None));
    let kept = heap.allocate(string("kept"));
    let lost = heap.allocate(string("lost"));
    link(&mut heap, root, kept);
    assert_eq!(heap.collect([root]), 1);
    assert_eq!(heap.live(), 2);
    assert!(matches!(heap.get(kept), Object::String(text) if text == "kept"));
    // The freed slot is the next one handed out.
    assert_eq!(heap.allocate(string("new")), lost);
}

#[test]
fn an_unreachable_cycle_is_collected() {
    let mut heap = Heap::new();
    let first = heap.allocate(cell(None));
    let second = heap.allocate(cell(Some(first)));
    link(&mut heap, first, second);
    let root = heap.allocate(cell(None));
    assert_eq!(heap.collect([root]), 2);
    assert_eq!(heap.live(), 1);
}

#[test]
fn a_reachable_cycle_survives_and_marking_terminates() {
    let mut heap = Heap::new();
    let first = heap.allocate(cell(None));
    let second = heap.allocate(cell(Some(first)));
    link(&mut heap, first, second);
    assert_eq!(heap.collect([second]), 0);
    assert_eq!(heap.live(), 2);
    // Marks are cleared, so a second collection sees the same thing.
    assert_eq!(heap.collect([second]), 0);
}

#[test]
fn objects_inside_lists_and_closures_are_followed() {
    let mut heap = Heap::new();
    let text = heap.allocate(string("x"));
    let ty = bazz_check::types::TypeTable::default().intern(bazz_check::types::Type::Int);
    let list = heap.allocate(Object::List {
        ty,
        items: vec![Value::Int(1), Value::Object(text)],
    });
    let scope = heap.allocate(cell(Some(list)));
    let this = heap.allocate(string("this"));
    let closure = heap.allocate(Object::Closure {
        unit: 0,
        ty,
        captures: vec![Value::Object(scope)],
        this: Some(Value::Object(this)),
        types: Vec::new(),
    });
    assert_eq!(heap.collect([closure]), 0);
    assert_eq!(heap.live(), 5);
}

#[test]
fn the_threshold_follows_the_live_set() {
    let mut heap = Heap::new();
    assert_eq!(heap.threshold(), INITIAL_THRESHOLD);
    let root = heap.allocate(cell(None));
    let mut previous = root;
    // A chain of cells, all reachable from the last one.
    for _ in 0..INITIAL_THRESHOLD * 3 {
        previous = heap.allocate(cell(Some(previous)));
    }
    assert!(heap.wants_collection());
    heap.collect([previous]);
    let live = INITIAL_THRESHOLD * 3 + 1;
    assert_eq!(heap.live(), live);
    assert_eq!(heap.threshold(), live * GROWTH_FACTOR);
    assert!(!heap.wants_collection());
    // When the live set shrinks, the threshold falls back, but never
    // below the initial value.
    heap.collect([root]);
    assert_eq!(heap.live(), 1);
    assert_eq!(heap.threshold(), INITIAL_THRESHOLD);
}
