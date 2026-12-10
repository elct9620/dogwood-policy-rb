use magnus::{Class, IntoValue, Object, RClass, RObject, Ruby, Value};

/// Builds a diagnostic the binding returns rather than raises: a plain object whose
/// readers expose the given instance variables.
pub fn new_diagnostic(ruby: &Ruby, class: RClass, ivars: &[(&str, Value)]) -> Value {
    let object = RObject::from_value(class.new_instance(()).unwrap()).unwrap();
    for (name, value) in ivars {
        object.ivar_set(*name, *value).unwrap();
    }
    object.into_value_with(ruby)
}

/// Runs Dogwood where Cedar can measure the stack it has left. Cedar denies a decision when
/// `stacker` reads too little stack, and that reading is wrong on musl's main thread, which
/// reports only its mapped part, and inside a Ruby Fiber, whose stack is not the thread's. When
/// the reading is short, `f` runs on a fresh stack of a known size; `f` must not call Ruby, whose
/// GC does not scan that stack.
pub fn on_core_stack<T>(f: impl FnOnce() -> T) -> T {
    const RED_ZONE: usize = 1024 * 1024;
    const STACK_SIZE: usize = 8 * 1024 * 1024;
    stacker::maybe_grow(RED_ZONE, STACK_SIZE, f)
}
