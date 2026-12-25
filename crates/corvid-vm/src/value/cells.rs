//! Refcounted heap-cell value types — `StructValue`, `ListValue`,
//! and `BoxedValue` along with their `*Inner` Arc-payloads.
//!
//! Each public handle owns one strong refcount tracked through
//! `HeapMeta` rather than the `Arc`'s internal counter, so the
//! cycle collector can re-target `strong` during reclamation
//! while leaving the `Arc` to manage the underlying allocation.
//! `Clone` retains, `Drop` hands the cell to
//! `cycle_collector::release_object` which decides between an
//! immediate free-zero-path and adding the cell to the candidate
//! buffer for trial deletion.

use indexmap::IndexMap;
use std::sync::{Arc, Mutex};

use corvid_ir::IrExpr;
use corvid_resolve::{DefId, LocalId};

use crate::cycle_collector;

use super::heap::HeapMeta;
use super::map_key::{is_compound_key, snapshot_key, MapKey};
use super::{ObjectRef, Value};

// Recursive Corvid types pass through a named record or variant. A back
// edge to the same pair has no additional fields to compare on this path.
fn compare_named_values(left: usize, right: usize, fields_equal: impl FnOnce() -> bool) -> bool {
    thread_local! {
        static ACTIVE: std::cell::RefCell<std::collections::HashSet<(usize, usize)>> = Default::default();
    }
    struct Comparing((usize, usize));
    impl Drop for Comparing {
        fn drop(&mut self) {
            ACTIVE.with_borrow_mut(|pairs| pairs.remove(&self.0));
        }
    }
    if !ACTIVE.with_borrow_mut(|pairs| pairs.insert((left, right))) {
        return true;
    }
    let _guard = Comparing((left, right));
    fields_equal()
}

#[derive(Debug)]
pub(crate) struct StructInner {
    pub(super) meta: HeapMeta,
    pub(super) type_id: DefId,
    pub(super) type_name: String,
    /// In declared order, as every constructor builds them, so a record
    /// prints, encodes and compares field by field the same every run.
    pub(super) fields: Mutex<Option<IndexMap<String, Value>>>,
}

#[derive(Debug)]
pub(crate) struct ListInner {
    pub(super) meta: HeapMeta,
    pub(super) items: Mutex<Option<Vec<Value>>>,
}

#[derive(Debug)]
pub(crate) struct BoxedInner {
    pub(super) meta: HeapMeta,
    pub(super) value: Mutex<Option<Value>>,
}

#[derive(Debug)]
pub struct StructValue(pub(super) Arc<StructInner>);

#[derive(Debug)]
pub struct ListValue(pub(super) Arc<ListInner>);

#[derive(Debug)]
pub struct BoxedValue(pub(super) Arc<BoxedInner>);

/// Sum-type value cell (slice 45h): owning type id/name, variant
/// index/name, and POSITIONAL payload fields. Immutable after
/// construction at the language level, but stored behind the same
/// Mutex-cell shape so the cycle collector's clear-payload path
/// works uniformly.
#[derive(Debug)]
pub struct EnumValue(pub(super) Arc<EnumInner>);

#[derive(Debug)]
pub(crate) struct EnumInner {
    pub(super) meta: HeapMeta,
    pub(super) type_id: DefId,
    pub(super) type_name: String,
    pub(super) variant_index: u32,
    pub(super) variant_name: String,
    pub(super) fields: Mutex<Option<Vec<Value>>>,
}

/// Closure cell (slice 45j): a lambda's parameter slots + body +
/// the BY-VALUE environment snapshot taken when the lambda
/// expression was evaluated. Snapshot values clone; heap cells
/// share (the capture copies handles, not cells). The env rides
/// the same `Mutex<Option<...>>` discipline as the other cells so
/// the cycle collector can clear it — a closure stored inside a
/// list it captured is a genuine cycle.
#[derive(Debug)]
pub struct ClosureValue(pub(super) Arc<ClosureInner>);

#[derive(Debug)]
pub(crate) struct ClosureInner {
    pub(super) meta: HeapMeta,
    pub(super) params: Vec<(LocalId, String)>,
    pub(super) body: IrExpr,
    pub(super) env: Mutex<Option<Vec<(LocalId, Value)>>>,
    /// Whether this closure only passes its arguments on to a named
    /// function: a declaration used as a value. Its body is that call.
    pub(super) forwards: bool,
    /// The hash of the function's source text, which names it in a
    /// durable job's journal (`corvid_ir::source_hash`): a lambda's own,
    /// or the declaration's it forwards to. `None` when the program was
    /// lowered without its source.
    pub(super) source_hash: Option<String>,
}

impl ClosureValue {
    pub fn new(
        params: Vec<(LocalId, String)>,
        body: IrExpr,
        env: Vec<(LocalId, Value)>,
        source_hash: Option<String>,
    ) -> Self {
        Self(Arc::new(ClosureInner {
            meta: HeapMeta::new(),
            params,
            body,
            env: Mutex::new(Some(env)),
            forwards: false,
            source_hash,
        }))
    }

    /// A named function used as a value: a closure whose body calls it
    /// with the closure's own arguments, and captures nothing.
    pub fn forwarding(params: Vec<(LocalId, String)>, call: IrExpr, source_hash: Option<String>) -> Self {
        Self(Arc::new(ClosureInner {
            meta: HeapMeta::new(),
            params,
            body: call,
            env: Mutex::new(Some(Vec::new())),
            forwards: true,
            source_hash,
        }))
    }

    /// What names this function in a durable job's journal, on both
    /// engines: the hash of its source text.
    pub fn source_hash(&self) -> Option<&str> {
        self.0.source_hash.as_deref()
    }

    /// Whether this closure only passes its arguments on to a named
    /// function ([`Self::forwarding`]).
    pub fn forwards(&self) -> bool {
        self.0.forwards
    }

    pub fn params(&self) -> &[(LocalId, String)] {
        &self.0.params
    }

    pub fn body(&self) -> &IrExpr {
        &self.0.body
    }

    pub fn env_cloned(&self) -> Vec<(LocalId, Value)> {
        let _access = cycle_collector::heap_access();
        self.0
            .env
            .lock()
            .expect("closure env lock poisoned")
            .as_ref()
            .cloned()
            .unwrap_or_default()
    }

    pub fn arity(&self) -> usize {
        self.0.params.len()
    }

    pub fn ptr_key(&self) -> usize {
        Arc::as_ptr(&self.0) as usize
    }
}

/// Map cell (slice 45g): insertion-ordered `(key, value)` pairs with
/// structural key equality. Vec-backed — O(n) lookup is fine for v1
/// map sizes; the representation can move to an index map later
/// without changing any semantics.
#[derive(Debug)]
pub struct MapValue(pub(super) Arc<MapInner>);

/// A map's entries: insertion-ordered, keyed by a hash that agrees with
/// `==`.
pub(super) type MapEntries = indexmap::IndexMap<MapKey, Value>;

#[derive(Debug)]
pub(crate) struct MapInner {
    pub(super) meta: HeapMeta,
    /// In insertion order, found by a hash that agrees with `==`
    /// (`map_key`), so lookup and insertion take constant time.
    pub(super) entries: Mutex<Option<MapEntries>>,
}

impl StructValue {
    pub fn new(
        type_id: DefId,
        type_name: impl Into<String>,
        fields: impl IntoIterator<Item = (String, Value)>,
    ) -> Self {
        Self(Arc::new(StructInner {
            meta: HeapMeta::new(),
            type_id,
            type_name: type_name.into(),
            fields: Mutex::new(Some(fields.into_iter().collect())),
        }))
    }

    pub fn type_id(&self) -> DefId {
        self.0.type_id
    }

    pub fn type_name(&self) -> &str {
        &self.0.type_name
    }

    pub fn get_field(&self, field: &str) -> Option<Value> {
        let _access = cycle_collector::heap_access();
        self.0
            .fields
            .lock()
            .expect("struct fields lock poisoned")
            .as_ref()
            .and_then(|fields| fields.get(field).cloned())
    }

    pub fn with_fields<R>(&self, f: impl FnOnce(&IndexMap<String, Value>) -> R) -> R {
        let _access = cycle_collector::heap_access();
        let guard = self.0.fields.lock().expect("struct fields lock poisoned");
        let fields = guard.as_ref().expect("struct payload already freed");
        f(fields)
    }

    pub fn ptr_key(&self) -> usize {
        Arc::as_ptr(&self.0) as usize
    }

    #[doc(hidden)]
    pub fn set_field(&self, field: impl Into<String>, value: Value) {
        let _access = cycle_collector::heap_access();
        let mut guard = self.0.fields.lock().expect("struct fields lock poisoned");
        let fields = guard.as_mut().expect("struct payload already freed");
        fields.insert(field.into(), value);
    }

    #[doc(hidden)]
    pub fn strong_count_for_tests(&self) -> usize {
        self.0.meta.strong_count()
    }
}

impl Clone for StructValue {
    fn clone(&self) -> Self {
        self.0.meta.retain();
        Self(self.0.clone())
    }
}

impl Drop for StructValue {
    fn drop(&mut self) {
        cycle_collector::release_object(ObjectRef::Struct(self.0.clone()));
    }
}

impl PartialEq for StructValue {
    fn eq(&self, other: &Self) -> bool {
        if Arc::ptr_eq(&self.0, &other.0) {
            return true;
        }
        // Release both locks before recursively comparing nested records.
        self.type_id() == other.type_id()
            && compare_named_values(self.ptr_key(), other.ptr_key(), ||
                self.with_fields(Clone::clone) == other.with_fields(Clone::clone))
    }
}

impl ListValue {
    pub fn new(items: impl IntoIterator<Item = Value>) -> Self {
        Self(Arc::new(ListInner {
            meta: HeapMeta::new(),
            items: Mutex::new(Some(items.into_iter().collect())),
        }))
    }

    pub fn len(&self) -> usize {
        let _access = cycle_collector::heap_access();
        self.0
            .items
            .lock()
            .expect("list items lock poisoned")
            .as_ref()
            .expect("list payload already freed")
            .len()
    }

    pub fn iter_cloned(&self) -> Vec<Value> {
        let _access = cycle_collector::heap_access();
        self.0
            .items
            .lock()
            .expect("list items lock poisoned")
            .as_ref()
            .expect("list payload already freed")
            .clone()
    }

    pub(crate) fn slice(&self, start: i64, end: i64) -> Self {
        let _access = cycle_collector::heap_access();
        let guard = self.0.items.lock().expect("list items lock poisoned");
        let items = guard.as_ref().expect("list payload already freed");
        let len = items.len() as i64;
        let start = start.clamp(0, len) as usize;
        let end = end.clamp(start as i64, len) as usize;
        Self::new(items[start..end].iter().cloned())
    }

    pub fn get(&self, idx: usize) -> Option<Value> {
        let _access = cycle_collector::heap_access();
        self.0
            .items
            .lock()
            .expect("list items lock poisoned")
            .as_ref()
            .and_then(|items| items.get(idx).cloned())
    }

    /// Replace the element at `idx` in place (slice 45b place
    /// assignment). Callers bounds-check first; out-of-range is a
    /// no-op here to keep the lock scope minimal.
    pub fn set(&self, idx: usize, value: Value) {
        let _access = cycle_collector::heap_access();
        if let Some(items) = self.0.items.lock().expect("list lock").as_mut() {
            if idx < items.len() {
                items[idx] = value;
            }
        }
    }

    /// Append an element in place (slice 45f `append`).
    pub fn push(&self, value: Value) {
        let _access = cycle_collector::heap_access();
        if let Some(items) = self.0.items.lock().expect("list lock").as_mut() {
            items.push(value);
        }
    }

    /// Reverse in place (slice 45f `reverse`).
    pub fn reverse_in_place(&self) {
        let _access = cycle_collector::heap_access();
        if let Some(items) = self.0.items.lock().expect("list lock").as_mut() {
            items.reverse();
        }
    }

    /// Sort in place with the provided comparator (slice 45f
    /// `sort`; the checker gates element types to Int/Float/String).
    pub fn sort_in_place_by(
        &self,
        cmp: impl FnMut(&Value, &Value) -> std::cmp::Ordering,
    ) {
        let _access = cycle_collector::heap_access();
        if let Some(items) = self.0.items.lock().expect("list lock").as_mut() {
            items.sort_by(cmp);
        }
    }

    pub fn ptr_key(&self) -> usize {
        Arc::as_ptr(&self.0) as usize
    }
}

impl Clone for ListValue {
    fn clone(&self) -> Self {
        self.0.meta.retain();
        Self(self.0.clone())
    }
}

impl Drop for ListValue {
    fn drop(&mut self) {
        cycle_collector::release_object(ObjectRef::List(self.0.clone()));
    }
}

impl PartialEq for ListValue {
    fn eq(&self, other: &Self) -> bool {
        self.iter_cloned() == other.iter_cloned()
    }
}

impl BoxedValue {
    pub fn new(value: Value) -> Self {
        Self(Arc::new(BoxedInner {
            meta: HeapMeta::new(),
            value: Mutex::new(Some(value)),
        }))
    }

    pub fn get(&self) -> Value {
        let _access = cycle_collector::heap_access();
        self.0
            .value
            .lock()
            .expect("boxed value lock poisoned")
            .as_ref()
            .expect("boxed payload already freed")
            .clone()
    }

    pub fn ptr_key(&self) -> usize {
        Arc::as_ptr(&self.0) as usize
    }
}

impl Clone for BoxedValue {
    fn clone(&self) -> Self {
        self.0.meta.retain();
        Self(self.0.clone())
    }
}

impl Drop for BoxedValue {
    fn drop(&mut self) {
        cycle_collector::release_object(ObjectRef::Boxed(self.0.clone()));
    }
}

impl EnumValue {
    pub fn new(
        type_id: DefId,
        type_name: impl Into<String>,
        variant_index: u32,
        variant_name: impl Into<String>,
        fields: Vec<Value>,
    ) -> Self {
        Self(Arc::new(EnumInner {
            meta: HeapMeta::new(),
            type_id,
            type_name: type_name.into(),
            variant_index,
            variant_name: variant_name.into(),
            fields: Mutex::new(Some(fields)),
        }))
    }

    pub fn type_id(&self) -> DefId {
        self.0.type_id
    }

    pub fn type_name(&self) -> &str {
        &self.0.type_name
    }

    pub fn variant_index(&self) -> u32 {
        self.0.variant_index
    }

    pub fn variant_name(&self) -> &str {
        &self.0.variant_name
    }

    pub fn fields_cloned(&self) -> Vec<Value> {
        let _access = cycle_collector::heap_access();
        self.0
            .fields
            .lock()
            .expect("enum lock")
            .as_ref()
            .cloned()
            .unwrap_or_default()
    }

    pub fn ptr_key(&self) -> usize {
        Arc::as_ptr(&self.0) as usize
    }
}

impl Clone for EnumValue {
    fn clone(&self) -> Self {
        self.0.meta.retain();
        Self(self.0.clone())
    }
}

impl Drop for EnumValue {
    fn drop(&mut self) {
        cycle_collector::release_object(ObjectRef::Enum(self.0.clone()));
    }
}

/// Structural equality: same owning type, same variant, equal
/// payload fields.
impl PartialEq for EnumValue {
    fn eq(&self, other: &Self) -> bool {
        if Arc::ptr_eq(&self.0, &other.0) {
            return true;
        }
        self.0.type_id == other.0.type_id
            && self.0.variant_index == other.0.variant_index
            && compare_named_values(self.ptr_key(), other.ptr_key(), || self.fields_cloned() == other.fields_cloned())
    }
}

impl MapValue {
    /// Build from entries; a later duplicate key WINS (Python dict
    /// literal semantics), keeping the first one's position.
    pub fn new(entries: impl IntoIterator<Item = (Value, Value)>) -> Self {
        let mut out = MapEntries::default();
        for (k, v) in entries {
            out.insert(stored_key(k), v);
        }
        Self(Arc::new(MapInner {
            meta: HeapMeta::new(),
            entries: Mutex::new(Some(out)),
        }))
    }

    pub fn len(&self) -> usize {
        let _access = cycle_collector::heap_access();
        self.0
            .entries
            .lock()
            .expect("map lock")
            .as_ref()
            .map(|e| e.len())
            .unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get_by_key(&self, key: &Value) -> Option<Value> {
        let _access = cycle_collector::heap_access();
        self.0
            .entries
            .lock()
            .expect("map lock")
            .as_ref()
            .and_then(|e| e.get(&MapKey(key.clone())).cloned())
    }

    pub fn insert_or_update(&self, key: Value, value: Value) {
        let _access = cycle_collector::heap_access();
        if let Some(entries) = self.0.entries.lock().expect("map lock").as_mut() {
            entries.insert(stored_key(key), value);
        }
    }

    /// Remove `key`, keeping the other entries in insertion order.
    pub fn remove(&self, key: &Value) -> Option<Value> {
        let _access = cycle_collector::heap_access();
        let mut guard = self.0.entries.lock().expect("map lock");
        guard.as_mut()?.shift_remove(&MapKey(key.clone()))
    }

    pub fn keys_cloned(&self) -> Vec<Value> {
        let _access = cycle_collector::heap_access();
        self.0
            .entries
            .lock()
            .expect("map lock")
            .as_ref()
            .map(|e| e.keys().map(|k| handed_out(&k.0)).collect())
            .unwrap_or_default()
    }

    pub fn values_cloned(&self) -> Vec<Value> {
        let _access = cycle_collector::heap_access();
        self.0
            .entries
            .lock()
            .expect("map lock")
            .as_ref()
            .map(|e| e.values().cloned().collect())
            .unwrap_or_default()
    }

    pub fn entries_cloned(&self) -> Vec<(Value, Value)> {
        let _access = cycle_collector::heap_access();
        self.0
            .entries
            .lock()
            .expect("map lock")
            .as_ref()
            .map(|e| e.iter().map(|(k, v)| (handed_out(&k.0), v.clone())).collect())
            .unwrap_or_default()
    }

    pub fn ptr_key(&self) -> usize {
        Arc::as_ptr(&self.0) as usize
    }
}

/// A key as the map stores it: a snapshot of a compound key, so a later
/// change to the program's value cannot reach inside the map.
fn stored_key(key: Value) -> MapKey {
    MapKey(if is_compound_key(&key) { snapshot_key(&key) } else { key })
}

/// A key as the map hands it out: another snapshot, so the program never
/// holds the map's own copy.
fn handed_out(key: &Value) -> Value {
    if is_compound_key(key) { snapshot_key(key) } else { key.clone() }
}

impl Clone for ClosureValue {
    fn clone(&self) -> Self {
        self.0.meta.retain();
        Self(self.0.clone())
    }
}

impl Drop for ClosureValue {
    fn drop(&mut self) {
        cycle_collector::release_object(ObjectRef::Closure(self.0.clone()));
    }
}

/// IDENTITY equality: a closure only equals itself (and its
/// clones). Structural function equality is undecidable; identity
/// matches Python's behavior for function objects.
impl PartialEq for ClosureValue {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Clone for MapValue {
    fn clone(&self) -> Self {
        self.0.meta.retain();
        Self(self.0.clone())
    }
}

impl Drop for MapValue {
    fn drop(&mut self) {
        cycle_collector::release_object(ObjectRef::Map(self.0.clone()));
    }
}

/// Structural, ORDER-INSENSITIVE equality (Python dict ==): same
/// length and every key maps to an equal value.
impl PartialEq for MapValue {
    fn eq(&self, other: &Self) -> bool {
        if Arc::ptr_eq(&self.0, &other.0) {
            return true;
        }
        let a = self.entries_cloned();
        if a.len() != other.len() {
            return false;
        }
        a.iter()
            .all(|(k, v)| other.get_by_key(k).is_some_and(|ov| ov == *v))
    }
}

impl PartialEq for BoxedValue {
    fn eq(&self, other: &Self) -> bool {
        self.get() == other.get()
    }
}
