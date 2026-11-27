pub fn target() {}

pub fn caller() {
    target();
}

pub fn wrapper() {
    caller();
}

pub fn shadow_case() {
    let target = || {};
    target();
}

pub fn two_calls() {
    target();
    caller();
}

pub trait Speak {
    fn speak(&self);
}

pub struct Dog;

impl Speak for Dog {
    fn speak(&self) {}
}

pub fn polymorphic(d: &dyn Speak) {
    d.speak();
}