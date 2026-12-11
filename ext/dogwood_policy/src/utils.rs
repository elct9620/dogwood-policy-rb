use std::{
    ffi::c_void,
    panic::{self, AssertUnwindSafe},
    ptr, thread,
};

use magnus::{
    time::{Offset, Timespec},
    Class, Error, IntoValue, Object, RClass, RObject, Ruby, Value,
};

/// Builds a diagnostic the binding returns rather than raises: a plain object whose
/// readers expose the given instance variables.
pub fn new_diagnostic(ruby: &Ruby, class: RClass, ivars: &[(&str, Value)]) -> Value {
    let object = RObject::from_value(class.new_instance(()).unwrap()).unwrap();
    for (name, value) in ivars {
        object.ivar_set(*name, *value).unwrap();
    }
    object.into_value_with(ruby)
}

/// A timestamp in seconds, as Dogwood keeps it, written to Ruby as a `Time` in UTC: the same
/// instant whatever the local zone, shown as Dogwood counts it.
pub struct UtcTime(pub i64);

impl IntoValue for UtcTime {
    fn into_value_with(self, handle: &Ruby) -> Value {
        let at = Timespec {
            tv_sec: self.0,
            tv_nsec: 0,
        };
        handle
            .time_timespec_new(at, Offset::utc())
            .unwrap()
            .into_value_with(handle)
    }
}

/// Runs Dogwood with the GVL released, so other Ruby threads keep running while it works. Only
/// work that takes milliseconds as the policy set, the trace or the schema grows is worth it:
/// parsing, lowering, validating, explaining, replaying and checking an action schema. A call
/// that takes a fraction of a millisecond keeps the GVL, since a thread that gives it up waits
/// for another busy thread's whole time slice, 100ms, to get it back; the official Python binding releases the GIL for every call,
/// where that wait is 5ms. `f` must not touch Ruby. `rb_thread_call_without_gvl2` never raises:
/// with an interrupt already pending it returns before calling, and `f` then runs holding the
/// GVL, leaving the interrupt to Ruby's next check. A panic in `f` is carried across the C frame
/// and resumed once the GVL is back.
/// An interrupt that arrived meanwhile, such as `Timeout`'s, is raised here as an `Err`, before
/// the result becomes a Ruby object, where magnus would not expect it.
pub fn without_gvl<F: FnOnce() -> T + Send, T: Send>(ruby: &Ruby, f: F) -> Result<T, Error> {
    struct Call<F, T> {
        f: Option<F>,
        result: Option<thread::Result<T>>,
    }

    unsafe extern "C" fn call<F: FnOnce() -> T, T>(data: *mut c_void) -> *mut c_void {
        let call = unsafe { &mut *data.cast::<Call<F, T>>() };
        if let Some(f) = call.f.take() {
            call.result = Some(panic::catch_unwind(AssertUnwindSafe(|| on_core_stack(f))));
        }
        ptr::null_mut()
    }

    let mut state = Call {
        f: Some(f),
        result: None,
    };
    unsafe {
        rb_sys::rb_thread_call_without_gvl2(
            Some(call::<F, T>),
            ptr::from_mut(&mut state).cast(),
            None,
            ptr::null_mut(),
        );
    }
    let value = match (state.result, state.f) {
        (Some(Ok(value)), _) => value,
        (Some(Err(payload)), _) => panic::resume_unwind(payload),
        (None, Some(f)) => on_core_stack(f),
        (None, None) => unreachable!("the call either ran or kept its closure"),
    };
    ruby.thread_check_ints()?;
    Ok(value)
}

/// Runs Dogwood where Cedar can measure the stack it has left: every call into the core runs
/// here, by way of `without_gvl` for long ones. Cedar denies a decision when
/// `stacker` reads too little stack, and that reading is wrong on musl's main thread, which
/// reports only its mapped part, and inside a Ruby Fiber, whose stack is not the thread's. When
/// the reading is short, `f` runs on a fresh stack of a known size; `f` must not call Ruby, whose
/// GC does not scan that stack.
pub fn on_core_stack<T>(f: impl FnOnce() -> T) -> T {
    const RED_ZONE: usize = 1024 * 1024;
    const STACK_SIZE: usize = 8 * 1024 * 1024;
    stacker::maybe_grow(RED_ZONE, STACK_SIZE, f)
}
