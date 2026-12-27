/* Ordered maps own a flat buffer of key/value pairs. The descriptor stays at
 * one address as the buffer grows, so aliases observe each update. A key is a
 * String or a value held as its canonical text (a Decimal, a time or currency
 * value, Bytes); `key_kind` is its comparison layout (`EqualityLayout`), so a
 * Decimal key finds `1.0` and `1.00` as one key, as `==` and the interpreter's
 * map do. An Int or Bool key is held in its slot as its value, as an Int value
 * is: the key kind alone says so, and such a key is never retained, released
 * or traced.
 *
 * A map of more than a few entries also keeps an index beside them: an
 * open-addressed table of entry positions, found by the key's hash
 * (`corvid_map_key_hash`), so a lookup takes one probe on average instead
 * of a pass over every entry. The entries alone keep the map's order; the
 * index only says where an entry is, and is rebuilt when an entry leaves
 * and the rest move up. */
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
/* A key's hash, agreeing with the comparison above, seeded per process. */
extern uint64_t corvid_map_key_hash(int64_t kind, void* key);

/* Below this many entries a pass over them is as quick as the index. */
#define CORVID_MAP_INDEX_FROM 8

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

/* `entries` stays the first field: native code reads a map's length
 * through it. */
typedef struct {
    map_slots* entries;
    int64_t capacity;
    int64_t owns_values;
    int64_t key_kind;
    /* Entry position + 1 for each used slot, 0 for an empty one; NULL
     * while the map is small. `index_size` is a power of two, at least
     * twice the entries. */
    int64_t* index;
    int64_t index_size;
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
    ordered_map* map = payload;
    free(map->index);
    corvid_release(map->entries);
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
    map->index = NULL;
    map->index_size = 0;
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

static int same_key(const ordered_map* map, void* stored, void* key) {
    return unboxed_keys(map->key_kind) ? stored == key
        : map->key_kind == CORVID_KEY_STRING ? corvid_string_eq(stored, key) != 0
        : corvid_map_keys_equal(map->key_kind, stored, key) != 0;
}

/* Put entry `at` in the index, which has room. */
static void index_place(ordered_map* map, int64_t at) {
    uint64_t mask = (uint64_t)map->index_size - 1;
    uint64_t probe = corvid_map_key_hash(map->key_kind, map->entries->slots[2 * at]) & mask;
    while (map->index[probe]) probe = (probe + 1) & mask;
    map->index[probe] = at + 1;
}

/* Make the index again from the entries, or drop it for a small map. */
static void index_rebuild(ordered_map* map) {
    free(map->index);
    map->index = NULL;
    map->index_size = 0;
    int64_t count = map->entries->count;
    if (count < CORVID_MAP_INDEX_FROM) return;
    int64_t size = 16;
    while (size < count * 2) {
        if (size > INT64_MAX / 4) abort();
        size *= 2;
    }
    map->index = calloc((size_t)size, sizeof(int64_t));
    if (!map->index) abort();
    map->index_size = size;
    for (int64_t i = 0; i < count; ++i) index_place(map, i);
}

/* Return the slot address so absence is distinct from a zero-valued slot. */
void* corvid_ordered_map_find(ordered_map* map, void* key) {
    map_slots* entries = map->entries;
    if (map->index) {
        uint64_t mask = (uint64_t)map->index_size - 1;
        uint64_t probe = corvid_map_key_hash(map->key_kind, key) & mask;
        for (int64_t at; (at = map->index[probe]); probe = (probe + 1) & mask) {
            if (same_key(map, entries->slots[(at - 1) * 2], key)) return &entries->slots[(at - 1) * 2 + 1];
        }
        return NULL;
    }
    for (int64_t i = 0; i < entries->count; ++i) {
        if (same_key(map, entries->slots[i * 2], key)) return &entries->slots[i * 2 + 1];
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
    if (map->index && entries->count * 2 <= map->index_size) index_place(map, entries->count - 1);
    else if (entries->count >= CORVID_MAP_INDEX_FROM) index_rebuild(map);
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
    /* The entries after it moved up one place, so every position the
     * index holds past it is out of date. Removing is already a pass over
     * those entries. */
    if (map->index) index_rebuild(map);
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
