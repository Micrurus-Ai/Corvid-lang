/* Ordered maps own a flat buffer of key/value pairs. The descriptor stays at
 * one address as the buffer grows, so aliases observe each update. A key is a
 * String or a value held as its canonical text (a Decimal, a time or currency
 * value, Bytes); `key_kind` is its comparison layout (`EqualityLayout`), so a
 * Decimal key finds `1.0` and `1.00` as one key, as `==` and the interpreter's
 * map do. An Int or Bool key is held in its slot as its value, as an Int value
 * is: the key kind alone says so, and such a key is never retained, released
 * or traced. */
#include "list_layout.h"
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct corvid_typeinfo {
    uint32_t size, flags;
    void (*destroy_fn)(void*);
    void (*trace_fn)(void*, void (*)(void*, void*), void*);
    void (*weak_fn)(void*);
    const struct corvid_typeinfo* elem_typeinfo;
    const char* name;
};

extern void* corvid_alloc_typed(long long, const struct corvid_typeinfo*);
extern void corvid_release(void*);
extern void corvid_retain(void*);
extern long long corvid_string_eq(void*, void*);
/* The runtime's by-value comparison for a non-String key kind. */
extern int64_t corvid_map_keys_equal(int64_t kind, void* a, void* b);

/* `EqualityLayout::Int` and `Bool`: keys held as their value. */
#define CORVID_KEY_INT 0
#define CORVID_KEY_BOOL 1
/* `EqualityLayout::String`: text keys compare as text. */
#define CORVID_KEY_STRING 3

static int unboxed_keys(int64_t key_kind) {
    return key_kind == CORVID_KEY_INT || key_kind == CORVID_KEY_BOOL;
}

typedef struct {
    int64_t count;
    void* slots[];
} map_slots;

typedef struct {
    map_slots* entries;
    int64_t capacity;
    int64_t owns_values;
    int64_t key_kind;
} ordered_map;

/* The comparison layout of this map's keys. */
int64_t corvid_ordered_map_key_kind(const ordered_map* map) {
    return map->key_kind;
}

/* Borrowed count followed by alternating key/value slots, valid until mutation. */
const void* corvid_ordered_map_entries(const ordered_map* map) {
    return map->entries;
}

static void destroy_entries(void* payload) {
    map_slots* entries = payload;
    for (int64_t i = 0; i < entries->count * 2; ++i) corvid_release(entries->slots[i]);
}

static void trace_entries(void* payload, void (*mark)(void*, void*), void* ctx) {
    map_slots* entries = payload;
    for (int64_t i = 0; i < entries->count * 2; ++i) mark(entries->slots[i], ctx);
}

static void destroy_keys(void* payload) {
    map_slots* entries = payload;
    for (int64_t i = 0; i < entries->count; ++i) corvid_release(entries->slots[2 * i]);
}

static void trace_keys(void* payload, void (*mark)(void*, void*), void* ctx) {
    map_slots* entries = payload;
    for (int64_t i = 0; i < entries->count; ++i) mark(entries->slots[2 * i], ctx);
}

static void destroy_values(void* payload) {
    map_slots* entries = payload;
    for (int64_t i = 0; i < entries->count; ++i) corvid_release(entries->slots[2 * i + 1]);
}

static void trace_values(void* payload, void (*mark)(void*, void*), void* ctx) {
    map_slots* entries = payload;
    for (int64_t i = 0; i < entries->count; ++i) mark(entries->slots[2 * i + 1], ctx);
}

static void destroy_map(void* payload) {
    corvid_release(((ordered_map*)payload)->entries);
}

static void trace_map(void* payload, void (*mark)(void*, void*), void* ctx) {
    mark(((ordered_map*)payload)->entries, ctx);
}

static const struct corvid_typeinfo entries_info = {
    0, 0, destroy_entries, trace_entries, NULL, NULL, "Map entries"
};
static const struct corvid_typeinfo scalar_entries_info = {
    0, 0, destroy_keys, trace_keys, NULL, NULL, "Map scalar entries"
};
static const struct corvid_typeinfo value_entries_info = {
    0, 0, destroy_values, trace_values, NULL, NULL, "Map entries by value keys"
};
static const struct corvid_typeinfo plain_entries_info = {
    0, 0, NULL, NULL, NULL, NULL, "Map plain entries"
};
const struct corvid_typeinfo corvid_typeinfo_OrderedMap = {
    sizeof(ordered_map), 0, destroy_map, trace_map, NULL, NULL, "Map"
};

static map_slots* allocate_entries(int64_t capacity, int64_t owns_values, int64_t key_kind) {
    if (capacity < 0 || capacity > (INT64_MAX - 8) / 16) abort();
    const struct corvid_typeinfo* info = unboxed_keys(key_kind)
        ? (owns_values ? &value_entries_info : &plain_entries_info)
        : (owns_values ? &entries_info : &scalar_entries_info);
    map_slots* entries = corvid_alloc_typed(8 + capacity * 16, info);
    entries->count = 0;
    return entries;
}

ordered_map* corvid_ordered_map_new_keyed(int64_t capacity, int64_t owns_values, int64_t key_kind) {
    ordered_map* map = corvid_alloc_typed(sizeof(ordered_map), &corvid_typeinfo_OrderedMap);
    map->entries = allocate_entries(capacity, owns_values, key_kind);
    map->owns_values = owns_values;
    map->capacity = capacity;
    map->key_kind = key_kind;
    return map;
}

/* A map with String keys. */
ordered_map* corvid_ordered_map_new_typed(int64_t capacity, int64_t owns_values) {
    return corvid_ordered_map_new_keyed(capacity, owns_values, CORVID_KEY_STRING);
}

/* Existing native objects use the original string-value constructor. */
ordered_map* corvid_ordered_map_new(int64_t capacity) {
    return corvid_ordered_map_new_typed(capacity, 1);
}

/* Return the slot address so absence is distinct from a zero-valued slot. */
void* corvid_ordered_map_find(ordered_map* map, void* key) {
    map_slots* entries = map->entries;
    for (int64_t i = 0; i < entries->count; ++i) {
        void* stored = entries->slots[i * 2];
        int64_t same = unboxed_keys(map->key_kind) ? stored == key
            : map->key_kind == CORVID_KEY_STRING ? corvid_string_eq(stored, key)
            : corvid_map_keys_equal(map->key_kind, stored, key);
        if (same) return &entries->slots[i * 2 + 1];
    }
    return NULL;
}

/* A missing key stops the program with the interpreter's sentence, said
 * once in the runtime (missing_map_key.rs). Inside a library call whose
 * code tests the slot next, the stop is held for the host and the call
 * returns 1, so this returns 0 (library failures LF-3c). */
extern unsigned char corvid_missing_map_key_stop(void* key);
extern unsigned char corvid_missing_map_value_key_stop(int64_t key_kind, int64_t key);

int64_t corvid_ordered_map_require_int(ordered_map* map, void* key) {
    void** slot = corvid_ordered_map_find(map, key);
    if (slot) return (intptr_t)*slot;
    if (unboxed_keys(map->key_kind)) corvid_missing_map_value_key_stop(map->key_kind, (int64_t)(intptr_t)key);
    else corvid_missing_map_key_stop(key);
    return 0;
}

/* Keys and heap values transfer an owned reference. Integer slots are unboxed. */
void corvid_ordered_map_set(ordered_map* map, void* key, void* value) {
    void** slot = corvid_ordered_map_find(map, key);
    if (slot) {
        void* old = *slot;
        *slot = value;
        if (map->owns_values) corvid_release(old);
        if (!unboxed_keys(map->key_kind)) corvid_release(key);
        return;
    }
    map_slots* entries = map->entries;
    if (entries->count == map->capacity) {
        int64_t capacity = map->capacity ? map->capacity * 2 : 4;
        map_slots* grown = allocate_entries(capacity, map->owns_values, map->key_kind);
        memcpy(grown->slots, entries->slots, entries->count * 16);
        grown->count = entries->count;
        entries->count = 0; /* transfer the stored references */
        map->entries = grown;
        map->capacity = capacity;
        corvid_release(entries);
        entries = grown;
    }
    int64_t i = entries->count++ * 2;
    entries->slots[i] = key;
    entries->slots[i + 1] = value;
}

/* `map.remove(key)`, once `corvid_ordered_map_find` found the entry whose
 * value `value_slot` is: the entry leaves the map and the entries after it
 * move up one place, so the rest keep their order. The key is let go; the
 * value's reference passes to the caller, which read it from the slot. */
void corvid_ordered_map_remove_at(ordered_map* map, void** value_slot) {
    map_slots* entries = map->entries;
    int64_t at = (value_slot - entries->slots - 1) / 2;
    if (!unboxed_keys(map->key_kind)) corvid_release(entries->slots[2 * at]);
    memmove(&entries->slots[2 * at], &entries->slots[2 * at + 2], (size_t)(entries->count - at - 1) * 16);
    entries->count--;
}

/* Snapshot into the normal native List<T> layout, retaining heap elements. */
void* corvid_ordered_map_snapshot(ordered_map* map, int64_t values, const struct corvid_typeinfo* list_info) {
    map_slots* entries = map->entries;
    // The caller supplies the result typeinfo. Older native objects use inline slots.
    map_slots* list;
    void** slots;
    if (list_info->flags & CORVID_TI_GROWABLE_LIST) {
        corvid_list* descriptor = corvid_list_new(entries->count, list_info);
        for (int64_t i = 0; i < entries->count; ++i) {
            void* item = entries->slots[2 * i + values];
            if (values ? map->owns_values : !unboxed_keys(map->key_kind)) corvid_retain(item);
            corvid_list_append(descriptor, (intptr_t)item);
        }
        return descriptor;
    }
    list = corvid_alloc_typed(8 + entries->count * 8, list_info);
    slots = list->slots;
    list->count = 0;
    for (int64_t i = 0; i < entries->count; ++i) {
        void* item = entries->slots[2 * i + values];
        if (values ? map->owns_values : !unboxed_keys(map->key_kind)) corvid_retain(item);
        slots[i] = item;
        list->count++;
    }
    return list;
}
