//! A `Tensor` in native code.
//!
//! A native tensor is a reference-counted heap object of the C allocator's
//! `corvid_typeinfo_Tensor`. Its 8-byte payload holds a pointer to a boxed
//! `Arc<corvid_models::TensorValue>`, the value the interpreter holds, so
//! the constructors' rules, `shape()`, `to_list()`, `==`, the JSON form and
//! (later) model calls are one implementation on both tiers. Compiled code
//! retains, releases and passes the object and never reads it; this module
//! is the only code that opens the box. The box is dropped when the
//! allocator frees the object (`corvid_tensor_drop_payload`).
//! (`docs/proposals/native-local-models.md`)

#![deny(clippy::undocumented_unsafe_blocks)]

use std::ffi::c_void;
use std::sync::Arc;

use corvid_models::{ElementType, TensorItems, TensorValue};

extern "C" {
    fn corvid_alloc_typed(payload_bytes: i64, typeinfo: *const c_void) -> *mut u8;
    fn corvid_list_append(list: *mut c_void, slot: i64);
    fn corvid_list_slots(payload: u64) -> *const u64;
    static corvid_typeinfo_Tensor: u8;
}

/// A new native tensor object holding `tensor`, with one reference.
pub(crate) fn new_tensor_object(tensor: Arc<TensorValue>) -> *mut c_void {
    let boxed = Box::into_raw(Box::new(tensor));
    // SAFETY: `corvid_typeinfo_Tensor` is a static the C runtime defines, so taking its
    // address is sound; `corvid_alloc_typed` takes the 8-byte payload size and that typeinfo,
    // and returns a live payload or ends the process, never null.
    let payload = unsafe { corvid_alloc_typed(8, std::ptr::addr_of!(corvid_typeinfo_Tensor).cast()) };
    // SAFETY: `payload` is a fresh 8-byte, 8-aligned payload no one else holds yet, so
    // writing the box pointer into it is in bounds; the object now owns the box, dropped by
    // `corvid_tensor_drop_payload` when the allocator frees it.
    unsafe { payload.cast::<*mut Arc<TensorValue>>().write(boxed) };
    payload.cast()
}

/// The tensor a native tensor object holds.
///
/// # Safety
/// `object` must be a live native tensor object, and stay live for as
/// long as the returned reference is used.
pub(crate) unsafe fn tensor_of<'a>(object: *const c_void) -> &'a Arc<TensorValue> {
    // SAFETY: `object` is a live native tensor (this function's contract), whose payload is
    // the 8-byte box pointer `new_tensor_object` wrote.
    let boxed = unsafe { object.cast::<*const Arc<TensorValue>>().read() };
    // SAFETY: the box stays allocated until the allocator frees the object, so the reference
    // is valid while the caller keeps `object` live, which `'a` must not outlast.
    unsafe { &*boxed }
}

/// Drops the boxed tensor of an object the allocator is freeing.
///
/// # Safety
/// Called once per object, by the allocator, with the object's payload.
#[no_mangle]
pub unsafe extern "C" fn corvid_tensor_drop_payload(payload: *mut c_void) {
    if payload.is_null() {
        return;
    }
    let slot = payload.cast::<*mut Arc<TensorValue>>();
    // SAFETY: the allocator passes a non-null payload of a native tensor object (this
    // function's contract), whose first 8 bytes are the box pointer.
    let boxed = unsafe { slot.read() };
    if !boxed.is_null() {
        // SAFETY: the same payload slot as just read; clearing it means a second call
        // finds null and drops nothing.
        unsafe { slot.write(std::ptr::null_mut()) };
        // SAFETY: `boxed` came from `Box::into_raw` in `new_tensor_object` and the slot that
        // held it is now cleared, so this is the box's only drop.
        drop(unsafe { Box::from_raw(boxed) });
    }
}

/// The element type a constructor names, as code generation numbers it:
/// `Float32`, `Float64`, `Int64`, `Int32`, `Bool` are 0 to 4.
pub fn element_code(element: ElementType) -> i64 {
    match element {
        ElementType::Float32 => 0,
        ElementType::Float64 => 1,
        ElementType::Int64 => 2,
        ElementType::Int32 => 3,
        ElementType::Bool => 4,
    }
}

fn element_of(code: i64) -> Option<ElementType> {
    Some(match code {
        0 => ElementType::Float32,
        1 => ElementType::Float64,
        2 => ElementType::Int64,
        3 => ElementType::Int32,
        4 => ElementType::Bool,
        _ => return None,
    })
}

/// The slots of a native list.
///
/// # Safety
/// `list` must be a live native list.
unsafe fn slots(list: u64) -> Vec<u64> {
    // SAFETY: `list` is a live native list (this function's contract), and every list
    // payload begins with its length as an `i64`.
    let length = unsafe { *(list as *const i64) }.max(0) as usize;
    // SAFETY: `corvid_list_slots` reads the live list's header to find its slots, inline
    // or grown.
    let slots = unsafe { corvid_list_slots(list) };
    // SAFETY: `index` is below the list's length, so it addresses a slot the list holds,
    // and nothing changes the list during this copy.
    (0..length).map(|index| unsafe { *slots.add(index) }).collect()
}

/// `Tensor.float32(values, shape)` and the other constructors: a new
/// tensor of `element` (see [`element_code`]) from a native list of its
/// items and a native `List<Int>` of sizes, by the rules the interpreter
/// uses (`TensorValue::build`). A tensor that breaks them stops the
/// program with a runtime error carrying the interpreter's message.
///
/// # Safety
/// `items` must be a live native list of `Float`s for a float element,
/// `Int`s for an integer element and `Bool`s for `Bool`; `shape` a live
/// native `List<Int>`.
#[no_mangle]
pub unsafe extern "C" fn corvid_tensor_new(element: i64, items: u64, shape: u64) -> *mut c_void {
    let Some(element) = element_of(element) else {
        say!("corvid: internal compiler error: unknown tensor element code {element}");
        std::process::abort()
    };
    // SAFETY: `items` is a live native list, as this function's `# Safety` requires.
    let held = unsafe { slots(items) };
    let items = match element {
        ElementType::Float32 | ElementType::Float64 => TensorItems::Floats(held.iter().map(|bits| f64::from_bits(*bits)).collect()),
        ElementType::Int64 | ElementType::Int32 => TensorItems::Ints(held.iter().map(|bits| *bits as i64).collect()),
        ElementType::Bool => TensorItems::Bools(held.iter().map(|bits| bits & 0xff != 0).collect()),
    };
    // SAFETY: `shape` is a live native `List<Int>`, as this function's `# Safety` requires.
    let sizes: Vec<i64> = unsafe { slots(shape) }.into_iter().map(|bits| bits as i64).collect();
    match TensorValue::build(element, items, &sizes) {
        Ok(tensor) => new_tensor_object(Arc::new(tensor)),
        // Inside a library a hoisted constructor's failure returns to the
        // host, with an empty tensor nobody reads in its place.
        Err(reason) if super::outage::hold_runtime_error(&reason) => {
            let empty = match element {
                ElementType::Float32 | ElementType::Float64 => TensorItems::Floats(Vec::new()),
                ElementType::Int64 | ElementType::Int32 => TensorItems::Ints(Vec::new()),
                ElementType::Bool => TensorItems::Bools(Vec::new()),
            };
            let empty = TensorValue::build(element, empty, &[0])
                .unwrap_or_else(|reason| panic!("internal error: an empty tensor is not valid: {reason}"));
            new_tensor_object(Arc::new(empty))
        }
        Err(reason) => super::native_scalar::runtime_trap(&reason),
    }
}

/// `tensor.shape()`: the sizes, appended to `list`, a fresh native
/// `List<Int>`, which is returned. A size beyond `Int` stops the program
/// with a runtime error, as on the interpreter.
///
/// # Safety
/// `tensor` must be a live native tensor and `list` a fresh native
/// `List<Int>`.
#[no_mangle]
pub unsafe extern "C" fn corvid_tensor_shape(tensor: *const c_void, list: *mut c_void) -> *mut c_void {
    // SAFETY: `tensor` is a live native tensor, as this function's `# Safety` requires, and
    // the reference is used only within this call.
    match unsafe { tensor_of(tensor) }.sizes() {
        Ok(sizes) => {
            for size in sizes {
                // SAFETY: `list` is a fresh native `List<Int>` (this function's contract), which
                // `corvid_list_append` grows as needed.
                unsafe { corvid_list_append(list, size) };
            }
            list
        }
        Err(reason) => super::native_scalar::runtime_trap(&reason),
    }
}

/// `tensor.to_list()`: the elements as Corvid holds them, appended to
/// `list`, a fresh native list of `Float`, `Int` or `Bool` as the tensor's
/// element is, which is returned.
///
/// # Safety
/// `tensor` must be a live native tensor and `list` a fresh native list of
/// the matching item type.
#[no_mangle]
pub unsafe extern "C" fn corvid_tensor_to_list(tensor: *const c_void, list: *mut c_void) -> *mut c_void {
    // SAFETY: `tensor` is a live native tensor, as this function's `# Safety` requires, and
    // the reference is used only within this call.
    match unsafe { tensor_of(tensor) }.items() {
        // SAFETY: `list` is a fresh native list of `Float` (this function's contract), which
        // `corvid_list_append` grows as needed.
        TensorItems::Floats(values) => values.into_iter().for_each(|x| unsafe { corvid_list_append(list, x.to_bits() as i64) }),
        // SAFETY: `list` is a fresh native list of `Int` (this function's contract).
        TensorItems::Ints(values) => values.into_iter().for_each(|n| unsafe { corvid_list_append(list, n) }),
        // SAFETY: `list` is a fresh native list of `Bool` (this function's contract).
        TensorItems::Bools(values) => values.into_iter().for_each(|b| unsafe { corvid_list_append(list, i64::from(b)) }),
    }
    list
}

/// `a == b` on two tensors: 1 when their elements, element type and shape
/// are equal, 0 otherwise, as the interpreter compares them.
///
/// # Safety
/// Both must be live native tensor objects.
#[no_mangle]
pub unsafe extern "C" fn corvid_tensor_eq(a: *const c_void, b: *const c_void) -> i64 {
    // SAFETY: `a` and `b` are live native tensors, as this function's `# Safety` requires, and
    // both references end with the comparison.
    i64::from(unsafe { tensor_of(a) } == unsafe { tensor_of(b) })
}

/// Two slots holding native tensor objects, compared as `==` compares
/// them: the structural-equality walker's entry for a `Tensor` field, item
/// or payload.
///
/// # Safety
/// Both slots must hold live native tensor objects.
pub(crate) unsafe fn slots_equal(left: u64, right: u64) -> bool {
    // SAFETY: both slots hold live native tensor objects, as this function's `# Safety`
    // requires, which is what `corvid_tensor_eq` asks.
    unsafe { corvid_tensor_eq(left as *const c_void, right as *const c_void) == 1 }
}

/// A tensor as a program's printed result shows it,
/// `Tensor<Float32, [1, 2]> [1.5, 2]`: the interpreter's form, from the
/// same `Display`.
///
/// # Safety
/// `tensor` must be a live native tensor.
#[no_mangle]
pub unsafe extern "C" fn corvid_tensor_display(tensor: *const c_void) -> crate::abi::CorvidString {
    // SAFETY: `tensor` is a live native tensor, as this function's `# Safety` requires, and
    // the reference ends once the text is made.
    super::strings::string_from_rust(unsafe { tensor_of(tensor) }.to_string())
}
