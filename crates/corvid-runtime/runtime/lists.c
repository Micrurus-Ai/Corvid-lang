/* Lists have a stable identity across append. Growable descriptors hold the
 * length, data pointer and capacity, followed by inline storage for literals.
 * Older inline-only descriptors are still understood by trace and destroy.
 */
#include "list_layout.h"
#include <stddef.h>
#include <stdio.h>
#include <stdint.h>
#include <string.h>
#include <stdlib.h>

#define CORVID_HEADER_BYTES 16

struct corvid_typeinfo {
    uint32_t size;
    uint32_t flags;
    void (*destroy_fn)(void*);
    void (*trace_fn)(void*, void (*marker)(void*, void*), void*);
    void (*weak_fn)(void*);
    const struct corvid_typeinfo* elem_typeinfo;
    const char* name;
};

typedef struct {
    long long refcount_word;
    const struct corvid_typeinfo* typeinfo;
} corvid_header;

extern void corvid_release(void* payload);
extern void corvid_retain(void* payload);
extern void* corvid_alloc_typed(long long bytes, const struct corvid_typeinfo* info);
extern void* corvid_try_alloc_typed(long long bytes, const struct corvid_typeinfo* info);
/* Stops the program in Rust (`ffi_bridge/number_method_exports.rs`) with
   the sentence the interpreter gives (`list_size::range_out_of_memory`). */
extern void corvid_range_out_of_memory(int64_t start, int64_t end, int64_t place);

static const struct corvid_typeinfo* list_info(const void* list) {
    return ((const corvid_header*)list - 1)->typeinfo;
}

int64_t* corvid_list_slots(void* payload) {
    if (list_info(payload)->flags & CORVID_TI_GROWABLE_LIST)
        return ((corvid_list*)payload)->data;
    return (int64_t*)payload + 1;
}

/* A read past a list's end stops the program in Rust
   (`corvid_list_bounds_error` in `ffi_bridge/outage.rs`), which ends a
   served run's record and charges it before the process ends. */

corvid_list* corvid_list_new(int64_t capacity, const struct corvid_typeinfo* info) {
    if (capacity < 0 || capacity > (INT64_MAX - (int64_t)sizeof(corvid_list)) / 8) abort();
    corvid_list* list = corvid_alloc_typed(sizeof(corvid_list) + capacity * 8, info);
    list->length = 0;
    list->capacity = capacity;
    list->data = (int64_t*)(list + 1);
    return list;
}

/* Iteration visits the entries present at loop entry, even if the body
 * mutates the source. Heap entries stay shared at the element level. */
corvid_list* corvid_list_snapshot(corvid_list* source, const struct corvid_typeinfo* info) {
    const int64_t count = source->length;
    corvid_list* result = corvid_list_new(count, info);
    memcpy(result->data, corvid_list_slots(source), (size_t)count * sizeof(int64_t));
    if (info->elem_typeinfo) {
        for (int64_t i = 0; i < count; i++) corvid_retain((void*)(intptr_t)result->data[i]);
    }
    result->length = count;
    return result;
}

/* `left + right`: a new list holding left's entries, then right's. The
 * operands are borrowed; each entry gains a reference in the result. */
corvid_list* corvid_list_concat(corvid_list* left, corvid_list* right, const struct corvid_typeinfo* info) {
    const int64_t left_count = left->length;
    const int64_t right_count = right->length;
    if (left_count > INT64_MAX - right_count) abort();
    corvid_list* result = corvid_list_new(left_count + right_count, info);
    memcpy(result->data, corvid_list_slots(left), (size_t)left_count * sizeof(int64_t));
    memcpy(result->data + left_count, corvid_list_slots(right), (size_t)right_count * sizeof(int64_t));
    if (info->elem_typeinfo) {
        for (int64_t i = 0; i < left_count + right_count; i++) corvid_retain((void*)(intptr_t)result->data[i]);
    }
    result->length = left_count + right_count;
    return result;
}

/* `list.slice(start, end)`: a new list of the entries from `start` up to,
 * not including, `end`. Both bounds are clamped as the interpreter clamps
 * them (`start` into 0..=length, `end` into start..=length), so a slice
 * never fails. The source is borrowed; each entry kept gains a reference. */
corvid_list* corvid_list_slice(corvid_list* source, int64_t start, int64_t end, const struct corvid_typeinfo* info) {
    const int64_t length = source->length;
    if (start < 0) start = 0;
    if (start > length) start = length;
    if (end < start) end = start;
    if (end > length) end = length;
    const int64_t count = end - start;
    corvid_list* result = corvid_list_new(count, info);
    memcpy(result->data, corvid_list_slots(source) + start, (size_t)count * sizeof(int64_t));
    if (info->elem_typeinfo) {
        for (int64_t i = 0; i < count; i++) corvid_retain((void*)(intptr_t)result->data[i]);
    }
    result->length = count;
    return result;
}

/* `range(start, end)`: a new list of the whole numbers from `start` up
   to, not including, `end`, as the interpreter makes it; empty when `end`
   is not past `start`. The count was checked against what a list can hold
   (`corvid_range_length`); memory the system will not give stops the
   program naming the range at `place`, as the interpreter stops. */
corvid_list* corvid_list_range(int64_t start, int64_t end, const struct corvid_typeinfo* info, int64_t place) {
    const int64_t count = end > start ? (int64_t)((uint64_t)end - (uint64_t)start) : 0;
    if (count < 0 || count > (INT64_MAX - (int64_t)sizeof(corvid_list)) / 8) abort();
    corvid_list* result = corvid_try_alloc_typed(sizeof(corvid_list) + count * 8, info);
    if (result == NULL) {
        corvid_range_out_of_memory(start, end, place);
        abort();
    }
    result->length = 0;
    result->capacity = count;
    result->data = (int64_t*)(result + 1);
    for (int64_t i = 0; i < count; i++) result->data[i] = start + i;
    result->length = count;
    return result;
}

/* `list.reverse()`: the slots change places, so no item is counted again
   or let go. */
void corvid_list_reverse(corvid_list* list) {
    int64_t* slots = corvid_list_slots(list);
    for (int64_t low = 0, high = list->length - 1; low < high; low++, high--) {
        const int64_t slot = slots[low];
        slots[low] = slots[high];
        slots[high] = slot;
    }
}

/* Called for both reference-count destruction and cycle collection. */
void corvid_list_free_storage(void* payload) {
    corvid_list* list = payload;
    if (list->data != (int64_t*)(list + 1)) free(list->data);
}

/* The incoming slot transfers one owned reference, if applicable. */
void corvid_list_append(corvid_list* list, int64_t slot) {
    if (list->length == list->capacity) {
        if (list->capacity > INT64_MAX / 16) abort();
        int64_t capacity = list->capacity ? list->capacity * 2 : 4;
        int64_t* data;
        if (list->data == (int64_t*)(list + 1)) {
            data = malloc((size_t)capacity * 8);
            if (!data) abort();
            memcpy(data, list->data, (size_t)list->length * 8);
        } else {
            data = realloc(list->data, (size_t)capacity * 8);
            if (!data) abort();
        }
        list->data = data;
        list->capacity = capacity;
    }
    list->data[list->length++] = slot;
}

/* Cut `list` to its first `length` items, in place, releasing the rest:
 * the end of the loop native code writes for `filter`, which has moved
 * each kept item forward in a copy made for it alone. Each slot owns one
 * reference, the slots past the cut included, so each is released once.
 * A length at or past the end leaves the list as it is. */
void corvid_list_truncate(corvid_list* list, int64_t length, const struct corvid_typeinfo* info) {
    if (length < 0) length = 0;
    if (length >= list->length) return;
    if (info->elem_typeinfo) {
        for (int64_t i = length; i < list->length; i++) corvid_release((void*)(intptr_t)list->data[i]);
    }
    list->length = length;
}

/* Shared destroy — installed on every refcounted-element list's typeinfo.
 * Walks the length prefix and releases each element. corvid_release
 * then frees the list's own block after this returns.
 */
void corvid_destroy_list(void* payload) {
    long long* p = (long long*)payload;
    long long length = p[0];
    int64_t* slots = corvid_list_slots(payload);
    for (long long i = 0; i < length; i++) {
        void* elem = (void*)(intptr_t)slots[i];
        if (elem != NULL) {
            corvid_release(elem);
        }
    }
}

/* Shared trace — installed on every list's typeinfo (refcounted-element
 * AND primitive-element). Invokes `marker(elem, ctx)` for each
 * refcounted element. No-op for primitive-element lists (elem_typeinfo
 * NULL) — prevents the List<Int> mis-trace bug the pre-typed-header
 * design would have hit (tracing Int slots as pointers).
 */
void corvid_trace_list(void* payload,
                       void (*marker)(void*, void*),
                       void* ctx) {
    corvid_header* h = (corvid_header*)((char*)payload - CORVID_HEADER_BYTES);
    if (h->typeinfo == NULL || h->typeinfo->elem_typeinfo == NULL) {
        /* primitive elements — nothing to trace */
        return;
    }
    long long* p = (long long*)payload;
    long long length = p[0];
    int64_t* slots = corvid_list_slots(payload);
    for (long long i = 0; i < length; i++) {
        void* elem = (void*)(intptr_t)slots[i];
        if (elem != NULL) {
            marker(elem, ctx);
        }
    }
}
