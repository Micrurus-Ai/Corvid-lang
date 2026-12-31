/* Corvid native runtime: refcounted heap allocations.
 *
 * Every refcounted Corvid value (String, Struct, List) sits behind a
 * 16-byte header:
 *
 *     [ refcount_word (8) | typeinfo_ptr (8) ]
 *     [ payload bytes...                     ]  <-- alloc returns here
 *
 * Header layout:
 *
 *   refcount_word (i64), bit-packed:
 *     bits  0..60  refcount
 *     bit   61     mark bit for the native cycle collector
 *     bit   62     color bit used by the VM Bacon-Rajan collector
 *     bit   63     sign bit reserved for the INT64_MIN immortal sentinel
 *
 *   typeinfo_ptr (const corvid_typeinfo*):
 *     points at a per-type metadata block emitted in .rodata by the
 *     codegen (or the runtime for built-ins like String).
 *
 * Hidden tracking-node prefix for cycle collection:
 *
 * Heap allocations actually allocate 24 bytes of hidden prefix BEFORE
 * the user-visible 16-byte header:
 *
 *   [ tracking_node (24) ][ refcount_word (8) | typeinfo_ptr (8) ][ payload ]
 *                         ^-- what user/retain/release see as "header"
 *                                              ^-- payload pointer returned
 *
 * The tracking node links every heap allocation into a global
 * doubly-linked list that the sweep walk traverses to find unmarked
 * (unreachable) objects. It also doubles as verifier scratch storage.
 *
 * Static-literal strings (in .rodata) have no tracking prefix because
 * they are never collected. The immortal refcount sentinel
 * short-circuits retain/release before any header access, and the
 * collector skips them by design.
 *
 * Non-atomic refcount: Corvid is single-threaded today.
 */

#include "list_layout.h"
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#if defined(_MSC_VER)
#pragma intrinsic(_ReturnAddress)
void* _ReturnAddress(void);
#define CORVID_CALLER_PC() _ReturnAddress()
#else
#define CORVID_CALLER_PC() __builtin_return_address(0)
#endif

static uint64_t corvid_now_ns(void) {
    struct timespec ts;
    timespec_get(&ts, TIME_UTC);
    return ((uint64_t)ts.tv_sec * 1000000000ULL) + (uint64_t)ts.tv_nsec;
}

static int corvid_profile_runtime_enabled(void) {
    static int cached = -1;
    if (cached < 0) {
        cached = getenv("CORVID_PROFILE_RUNTIME") != NULL ? 1 : 0;
    }
    return cached;
}

#define CORVID_HEADER_BYTES 16

#define CORVID_REFCOUNT_IMMORTAL ((long long)INT64_MIN)
#define CORVID_RC_MASK 0x1FFFFFFFFFFFFFFFLL
#define CORVID_MARK_BIT (1LL << 61)

typedef struct corvid_typeinfo {
    uint32_t size;
    uint32_t flags;
    void (*destroy_fn)(void*);
    void (*trace_fn)(void*, void (*marker)(void*, void*), void*);
    void (*weak_fn)(void*);
    const struct corvid_typeinfo* elem_typeinfo;
    const char* name;
} corvid_typeinfo;

#define CORVID_TI_CYCLIC_CAPABLE 0x01u
#define CORVID_TI_HAS_WEAK_REFS 0x02u
#define CORVID_TI_IS_LIST 0x04u
#define CORVID_TI_LINEAR_CAPABLE 0x08u
#define CORVID_TI_REGION_ALLOCATABLE 0x10u
#define CORVID_TI_REUSE_SHAPE_HINT 0x20u

typedef struct {
    long long refcount_word;
    const corvid_typeinfo* typeinfo;
} corvid_header;

typedef struct corvid_tracking_node {
    struct corvid_tracking_node* next;
    struct corvid_tracking_node* prev;
    const void* last_retain_pc;
    const void* last_release_pc;
    unsigned long long verify_epoch;
    unsigned long long verify_expected_tagged;
    /* The collector's scratch count: the references to this block from
     * outside the heap (collector.c, trial deletion). */
    long long gc_external;
    /* Stamped by each collection on every block it finds in the live
     * list, so a reference to anything else is caught before the
     * collector writes through it (collector.c). It also keeps the node
     * a multiple of 16 bytes, so payload alignment is unchanged. */
    unsigned long long gc_live_stamp;
} corvid_tracking_node;

#define CORVID_TRACKING_BYTES (sizeof(corvid_tracking_node))

corvid_tracking_node* corvid_live_head = NULL;

/*
 * Fixed-size pooling for small typed blocks.
 *
 * This is intentionally narrow:
 * - only payload sizes that exactly match `typeinfo->size`
 * - only payload sizes up to CORVID_POOL_MAX_PAYLOAD_BYTES
 * - variable-sized payloads still go through malloc/free
 */
#define CORVID_POOL_BUCKET_STRIDE 8
#define CORVID_POOL_MAX_PAYLOAD_BYTES 256
#define CORVID_POOL_BUCKETS \
    (CORVID_POOL_MAX_PAYLOAD_BYTES / CORVID_POOL_BUCKET_STRIDE)
#define CORVID_POOL_MAX_CACHED_BYTES_PER_BUCKET (2 * 1024 * 1024)

static corvid_tracking_node* corvid_pool_heads[CORVID_POOL_BUCKETS] = {0};
static long long corvid_pool_cached_counts[CORVID_POOL_BUCKETS] = {0};

static size_t corvid_pool_bucket_index(size_t payload_bytes) {
    if (payload_bytes == 0 || payload_bytes > CORVID_POOL_MAX_PAYLOAD_BYTES
        || (payload_bytes % CORVID_POOL_BUCKET_STRIDE) != 0) {
        return (size_t)-1;
    }
    return (payload_bytes / CORVID_POOL_BUCKET_STRIDE) - 1;
}

static long long corvid_pool_cached_cap_for_payload_bytes(size_t payload_bytes) {
    size_t bucket = corvid_pool_bucket_index(payload_bytes);
    if (bucket == (size_t)-1) return 0;

    size_t block_bytes = CORVID_TRACKING_BYTES + CORVID_HEADER_BYTES + payload_bytes;
    if (block_bytes == 0) return 0;

    long long cap =
        (long long)(CORVID_POOL_MAX_CACHED_BYTES_PER_BUCKET / block_bytes);
    return cap > 0 ? cap : 1;
}

static corvid_tracking_node* corvid_pool_take(long long payload_bytes,
                                              const corvid_typeinfo* typeinfo) {
    if (typeinfo == NULL || typeinfo->size == 0) return NULL;
    if ((long long)typeinfo->size != payload_bytes) return NULL;

    size_t bucket = corvid_pool_bucket_index((size_t)payload_bytes);
    if (bucket == (size_t)-1) return NULL;

    corvid_tracking_node* node = corvid_pool_heads[bucket];
    if (node != NULL) {
        corvid_pool_heads[bucket] = node->next;
        corvid_pool_cached_counts[bucket]--;
        node->next = NULL;
        node->prev = NULL;
    }
    return node;
}

static void corvid_pool_put(corvid_tracking_node* node,
                            const corvid_typeinfo* typeinfo) {
    if (typeinfo == NULL || typeinfo->size == 0) {
        free((void*)node);
        return;
    }

    size_t bucket = corvid_pool_bucket_index(typeinfo->size);
    if (bucket == (size_t)-1) {
        free((void*)node);
        return;
    }

    if (corvid_pool_cached_counts[bucket]
        >= corvid_pool_cached_cap_for_payload_bytes(typeinfo->size)) {
        free((void*)node);
        return;
    }

    node->prev = NULL;
    node->next = corvid_pool_heads[bucket];
    corvid_pool_heads[bucket] = node;
    corvid_pool_cached_counts[bucket]++;
}

long long corvid_pool_cached_blocks_for_size(long long payload_bytes) {
    if (payload_bytes <= 0) return 0;
    size_t bucket = corvid_pool_bucket_index((size_t)payload_bytes);
    if (bucket == (size_t)-1) return 0;
    return corvid_pool_cached_counts[bucket];
}

long long corvid_pool_cached_cap_for_size(long long payload_bytes) {
    if (payload_bytes <= 0) return 0;
    return corvid_pool_cached_cap_for_payload_bytes((size_t)payload_bytes);
}

extern void corvid_weak_clear_self(void* payload);

static void corvid_trace_String_fn(void* payload,
                                   void (*marker)(void*, void*),
                                   void* ctx) {
    (void)payload;
    (void)marker;
    (void)ctx;
}

const corvid_typeinfo corvid_typeinfo_String = {
    .size = 0,
    .flags = 0,
    .destroy_fn = NULL,
    .trace_fn = corvid_trace_String_fn,
    .weak_fn = corvid_weak_clear_self,
    .elem_typeinfo = NULL,
    .name = "String",
};

/* A native `Secret` (native dispatch N3): an 8-byte payload holding a
 * pointer to the runtime's boxed `corvid_crypto::Secret`. Compiled code
 * only retains, releases and passes it; the runtime's exports open it.
 * The box is dropped from `weak_fn`, which runs on final release and on
 * collector sweep alike, so a secret inside a collected cycle is freed
 * too. A separate type means nothing walking values by their type
 * information can take a secret for a string. */
extern void corvid_secret_drop_payload(void* payload);

static void corvid_clear_secret(void* payload) {
    corvid_weak_clear_self(payload);
    corvid_secret_drop_payload(payload);
}

const corvid_typeinfo corvid_typeinfo_Secret = {
    .size = 8,
    .flags = 0,
    .destroy_fn = NULL,
    .trace_fn = corvid_trace_String_fn,
    .weak_fn = corvid_clear_secret,
    .elem_typeinfo = NULL,
    .name = "Secret",
};

/* A native `Tensor` (native local models NL-1): an 8-byte payload
 * holding a pointer to the runtime's boxed `Arc<TensorValue>`, the value
 * the interpreter holds. Compiled code only retains, releases and passes
 * it; the runtime's exports open it. Dropped from `weak_fn`, on final
 * release and collector sweep alike, as a secret is. */
extern void corvid_tensor_drop_payload(void* payload);

static void corvid_clear_tensor(void* payload) {
    corvid_weak_clear_self(payload);
    corvid_tensor_drop_payload(payload);
}

const corvid_typeinfo corvid_typeinfo_Tensor = {
    .size = 8,
    .flags = 0,
    .destroy_fn = NULL,
    .trace_fn = corvid_trace_String_fn,
    .weak_fn = corvid_clear_tensor,
    .elem_typeinfo = NULL,
    .name = "Tensor",
};

/* A native `DbHandle` (std:db in a built program): an 8-byte payload
 * holding a pointer to the runtime's boxed `Arc<DbHandleInner>`, the
 * connection the interpreter holds. Compiled code only retains, releases
 * and passes it; the runtime's db exports open it. Dropped from
 * `weak_fn`, on final release and collector sweep alike, as a tensor is,
 * and the connection closes when its last handle goes. */
extern void corvid_db_handle_drop_payload(void* payload);

static void corvid_clear_db_handle(void* payload) {
    corvid_weak_clear_self(payload);
    corvid_db_handle_drop_payload(payload);
}

const corvid_typeinfo corvid_typeinfo_DbHandle = {
    .size = 8,
    .flags = 0,
    .destroy_fn = NULL,
    .trace_fn = corvid_trace_String_fn,
    .weak_fn = corvid_clear_db_handle,
    .elem_typeinfo = NULL,
    .name = "DbHandle",
};

/* A native `JsonValue` (std:json and `db_query_rows` in a built program):
 * an 8-byte payload holding a pointer to the runtime's boxed
 * `Arc<serde_json::Value>`, the value the interpreter holds. Compiled code
 * only retains, releases and passes it; the runtime's codec and json
 * reads open it. Dropped from `weak_fn`, as a database handle is. */
extern void corvid_json_value_drop_payload(void* payload);

static void corvid_clear_json_value(void* payload) {
    corvid_weak_clear_self(payload);
    corvid_json_value_drop_payload(payload);
}

const corvid_typeinfo corvid_typeinfo_JsonValue = {
    .size = 8,
    .flags = 0,
    .destroy_fn = NULL,
    .trace_fn = corvid_trace_String_fn,
    .weak_fn = corvid_clear_json_value,
    .elem_typeinfo = NULL,
    .name = "JsonValue",
};

/* A native `JsonBuilder` (std:json's builder in a built program): an
 * 8-byte payload holding a pointer to the runtime's boxed
 * `Arc<Mutex<Map>>`, the builder the interpreter holds. Compiled code
 * only retains, releases and passes it; the runtime's builder calls open
 * it. Dropped from `weak_fn`, as a JSON value is. */
extern void corvid_json_builder_drop_payload(void* payload);

static void corvid_clear_json_builder(void* payload) {
    corvid_weak_clear_self(payload);
    corvid_json_builder_drop_payload(payload);
}

const corvid_typeinfo corvid_typeinfo_JsonBuilder = {
    .size = 8,
    .flags = 0,
    .destroy_fn = NULL,
    .trace_fn = corvid_trace_String_fn,
    .weak_fn = corvid_clear_json_builder,
    .elem_typeinfo = NULL,
    .name = "JsonBuilder",
};

/* A native `Stream` (native streamed prompts NS-2): an 8-byte payload
 * holding a pointer to the runtime's boxed stream of a prompt's answer.
 * Compiled code only retains, releases and passes it; a `for` loop reads
 * it through the runtime's exports. Dropped from `weak_fn`, on final
 * release and collector sweep alike, as a tensor is: dropping it cancels
 * a request whose answer was not read to its end. */
extern void corvid_stream_drop_payload(void* payload);

static void corvid_clear_stream(void* payload) {
    corvid_weak_clear_self(payload);
    corvid_stream_drop_payload(payload);
}

const corvid_typeinfo corvid_typeinfo_Stream = {
    .size = 8,
    .flags = 0,
    .destroy_fn = NULL,
    .trace_fn = corvid_trace_String_fn,
    .weak_fn = corvid_clear_stream,
    .elem_typeinfo = NULL,
    .name = "Stream",
};

/* The sources of a grounded heap value (a string, a record, a list) are
 * an attestation the bridge keeps keyed by the value's address. They must
 * be forgotten when the value is freed, before the allocator can hand
 * that address to another value, which would otherwise read them.
 *
 * A value given an attestation is tracked: its type info is replaced by a
 * copy whose `weak_fn`, which runs on final release and on a collector
 * sweep alike, forgets the address and then runs the type's own
 * `weak_fn`. There is one copy per type, made the first time a value of
 * that type is tracked and kept for the life of the process. */
static void (*forget_grounded_pointer)(void*);

typedef struct {
    const corvid_typeinfo* plain;
    corvid_typeinfo grounded;
} corvid_grounded_typeinfo;

static corvid_grounded_typeinfo** corvid_grounded_typeinfos = NULL;
static size_t corvid_grounded_typeinfo_count = 0;
static size_t corvid_grounded_typeinfo_capacity = 0;

static void corvid_clear_grounded_value(void* payload) {
    corvid_header* h = (corvid_header*)((char*)payload - CORVID_HEADER_BYTES);
    forget_grounded_pointer(payload);
    for (size_t i = 0; i < corvid_grounded_typeinfo_count; i++) {
        corvid_grounded_typeinfo* entry = corvid_grounded_typeinfos[i];
        if (&entry->grounded == h->typeinfo) {
            if (entry->plain->weak_fn != NULL) {
                entry->plain->weak_fn(payload);
            }
            return;
        }
    }
}

/* Called once by the bridge before any grounded value is tracked. */
void corvid_init_grounded_cleanup(void (*forget)(void*)) {
    forget_grounded_pointer = forget;
}

/* Track `payload`, a heap value that has just been given an attestation.
 * A null, a static value, which is never freed, and a value already
 * tracked are left as they are. */
void corvid_track_grounded_value(void* payload) {
    if (payload == NULL) return;
    corvid_header* h = (corvid_header*)((char*)payload - CORVID_HEADER_BYTES);
    if (h->refcount_word == CORVID_REFCOUNT_IMMORTAL || h->typeinfo == NULL) return;
    if (h->typeinfo->weak_fn == corvid_clear_grounded_value) return;
    for (size_t i = 0; i < corvid_grounded_typeinfo_count; i++) {
        if (corvid_grounded_typeinfos[i]->plain == h->typeinfo) {
            h->typeinfo = &corvid_grounded_typeinfos[i]->grounded;
            return;
        }
    }
    if (corvid_grounded_typeinfo_count == corvid_grounded_typeinfo_capacity) {
        size_t capacity = corvid_grounded_typeinfo_capacity == 0 ? 16 : corvid_grounded_typeinfo_capacity * 2;
        corvid_grounded_typeinfo** grown =
            realloc(corvid_grounded_typeinfos, capacity * sizeof(corvid_grounded_typeinfo*));
        if (grown == NULL) {
            fprintf(stderr, "corvid: out of memory tracking a grounded value\n");
            abort();
        }
        corvid_grounded_typeinfos = grown;
        corvid_grounded_typeinfo_capacity = capacity;
    }
    corvid_grounded_typeinfo* entry = malloc(sizeof(corvid_grounded_typeinfo));
    if (entry == NULL) {
        fprintf(stderr, "corvid: out of memory tracking a grounded value\n");
        abort();
    }
    entry->plain = h->typeinfo;
    entry->grounded = *h->typeinfo;
    entry->grounded.weak_fn = corvid_clear_grounded_value;
    corvid_grounded_typeinfos[corvid_grounded_typeinfo_count++] = entry;
    h->typeinfo = &entry->grounded;
}

/* A grounded number or boolean in native code (grounded methods GM-4a):
 * an 8-byte payload holding the value's bits (an Int, a Float's bits, or
 * 0 or 1 for a Bool). Its sources are an attestation keyed by this
 * pointer, as every grounded heap value's are, and forgotten here: on
 * final release and collector sweep alike. Its type exists only grounded,
 * so it carries the cleanup itself and needs no tracking. The bridge
 * installs the callback before it makes the first one. */
static void corvid_clear_grounded_number(void* payload) {
    forget_grounded_pointer(payload);
    corvid_weak_clear_self(payload);
}

const corvid_typeinfo corvid_typeinfo_GroundedNumber = {
    .size = 8,
    .flags = 0,
    .destroy_fn = NULL,
    .trace_fn = corvid_trace_String_fn,
    .weak_fn = corvid_clear_grounded_number,
    .elem_typeinfo = NULL,
    .name = "GroundedNumber",
};

long long corvid_alloc_count = 0;
long long corvid_release_count = 0;
long long corvid_retain_call_count = 0;
long long corvid_release_call_count = 0;
static long long corvid_live_object_count_total = 0;
static long long corvid_live_object_peak_total = 0;
static uint64_t corvid_bench_rc_release_ns_total = 0;

long long corvid_safepoint_count = 0;

void corvid_safepoint_notify(void) { corvid_safepoint_count++; }

long long corvid_gc_trigger_threshold = 0;
static long long corvid_allocs_since_gc = 0;

void corvid_gc(void);

void* corvid_try_alloc_typed(long long payload_bytes, const corvid_typeinfo* typeinfo);

void* corvid_alloc_typed(long long payload_bytes, const corvid_typeinfo* typeinfo) {
    void* payload = corvid_try_alloc_typed(payload_bytes, typeinfo);
    if (payload == NULL) {
        fprintf(stderr, "corvid: out of memory (requested %lld bytes)\n",
                payload_bytes);
        exit(1);
    }
    return payload;
}

/* `corvid_alloc_typed`, except that memory the system will not give is
 * answered with NULL, so a caller that knows what it was building can
 * stop the program with a sentence that names it
 * (`corvid_list_range`). */
void* corvid_try_alloc_typed(long long payload_bytes, const corvid_typeinfo* typeinfo) {
    if (payload_bytes < 0) {
        fprintf(stderr,
                "corvid: corvid_alloc_typed called with negative size %lld\n",
                payload_bytes);
        exit(1);
    }
    if (typeinfo == NULL) {
        fprintf(stderr, "corvid: corvid_alloc_typed called with NULL typeinfo\n");
        exit(1);
    }

    size_t total = CORVID_TRACKING_BYTES + CORVID_HEADER_BYTES + (size_t)payload_bytes;
    corvid_tracking_node* node = corvid_pool_take(payload_bytes, typeinfo);
    char* raw = (char*)node;

    if (raw == NULL) {
        raw = (char*)malloc(total);
        if (raw == NULL) {
            return NULL;
        }
        node = (corvid_tracking_node*)raw;
    }

    corvid_header* h = (corvid_header*)(raw + CORVID_TRACKING_BYTES);
    h->refcount_word = 1;
    h->typeinfo = typeinfo;

    /* A block's slots start empty. The collector traces every live
     * block, and a collection can run before the caller writes the
     * slots: inside this allocation, or while the program allocates the
     * values those slots will hold. A slot not yet written must read as
     * no value (NULL, an empty list, tag 0), never as whatever the
     * memory held before. A string's bytes are never traced, so text
     * skips this. */
    if (typeinfo->trace_fn != corvid_trace_String_fn && payload_bytes > 0) {
        memset((char*)h + CORVID_HEADER_BYTES, 0, (size_t)payload_bytes);
    }

    node->last_retain_pc = CORVID_CALLER_PC();
    node->last_release_pc = NULL;
    node->verify_epoch = 0;
    node->verify_expected_tagged = 0;

    node->next = corvid_live_head;
    node->prev = NULL;
    if (corvid_live_head != NULL) {
        corvid_live_head->prev = node;
    }
    corvid_live_head = node;
    corvid_live_object_count_total++;
    if (corvid_live_object_count_total > corvid_live_object_peak_total) {
        corvid_live_object_peak_total = corvid_live_object_count_total;
    }

    corvid_alloc_count++;
    corvid_allocs_since_gc++;

    if (corvid_gc_trigger_threshold > 0
        && corvid_allocs_since_gc >= corvid_gc_trigger_threshold) {
        corvid_allocs_since_gc = 0;
        corvid_gc();
    }

    return (void*)((char*)h + CORVID_HEADER_BYTES);
}

void corvid_free_block(corvid_header* h) {
    if (h->typeinfo && (h->typeinfo->flags & CORVID_TI_GROWABLE_LIST)) {
        corvid_list_free_storage((char*)h + CORVID_HEADER_BYTES);
    }
    corvid_tracking_node* node =
        (corvid_tracking_node*)((char*)h - CORVID_TRACKING_BYTES);
    if (node->prev != NULL) {
        node->prev->next = node->next;
    } else {
        corvid_live_head = node->next;
    }
    if (node->next != NULL) {
        node->next->prev = node->prev;
    }
    if (corvid_live_object_count_total > 0) {
        corvid_live_object_count_total--;
    }
    corvid_pool_put(node, h->typeinfo);
}

void corvid_retain(void* payload) {
    const void* caller_pc = CORVID_CALLER_PC();
    corvid_retain_call_count++;
    if (payload == NULL) return;

    corvid_header* h = (corvid_header*)((char*)payload - CORVID_HEADER_BYTES);
    if (h->refcount_word == CORVID_REFCOUNT_IMMORTAL) return;

    h->refcount_word++;
    corvid_tracking_node* node =
        (corvid_tracking_node*)((char*)h - CORVID_TRACKING_BYTES);
    node->last_retain_pc = caller_pc;
}

void corvid_release(void* payload) {
    uint64_t start_ns = corvid_profile_runtime_enabled() ? corvid_now_ns() : 0;
    const void* caller_pc = CORVID_CALLER_PC();
    corvid_release_call_count++;
    if (payload == NULL) return;

    corvid_header* h = (corvid_header*)((char*)payload - CORVID_HEADER_BYTES);
    if (h->refcount_word == CORVID_REFCOUNT_IMMORTAL) return;

    corvid_tracking_node* node =
        (corvid_tracking_node*)((char*)h - CORVID_TRACKING_BYTES);
    node->last_release_pc = caller_pc;

    long long previous = h->refcount_word;
    h->refcount_word = previous - 1;
    long long prev_rc = previous & CORVID_RC_MASK;

    if (prev_rc == 1) {
        if (h->typeinfo != NULL && h->typeinfo->weak_fn != NULL) {
            h->typeinfo->weak_fn(payload);
        }
        if (h->typeinfo != NULL && h->typeinfo->destroy_fn != NULL) {
            h->typeinfo->destroy_fn(payload);
        }
        corvid_release_count++;
        corvid_free_block(h);
    } else if (prev_rc <= 0) {
        fprintf(stderr,
                "corvid: corvid_release on already-freed allocation (refcount was %lld)\n",
                prev_rc);
        exit(1);
    }
    if (start_ns != 0) {
        corvid_bench_rc_release_ns_total += corvid_now_ns() - start_ns;
    }
}

uint64_t corvid_bench_rc_release_ns(void) {
    return corvid_bench_rc_release_ns_total;
}

long long corvid_live_object_count(void) {
    return corvid_live_object_count_total;
}

long long corvid_live_object_peak(void) {
    return corvid_live_object_peak_total;
}

void corvid_reset_live_object_peak(void) {
    corvid_live_object_peak_total = corvid_live_object_count_total;
}

void corvid_reset_gc_alloc_counter(void) {
    corvid_allocs_since_gc = 0;
}
