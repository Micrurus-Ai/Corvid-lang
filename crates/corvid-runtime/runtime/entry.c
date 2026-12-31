/* Corvid native runtime: entry-agent helpers.
 *
 * The codegen emits its own `main(int argc, char** argv)`
 * via Cranelift, signature-aware per program. That generated main
 * uses the helpers in this file to:
 *
 *   - print the entry agent's return value (print_i64 / _f64 / _string)
 *   - register the leak-detector printer via atexit (corvid_init →
 *     atexit(corvid_on_exit))
 *
 * The program's arguments are read by the Rust runtime
 * (`corvid_entry_argument_count` and `corvid_entry_argument` in
 * `ffi_bridge/entry_argument_exports.rs`), by the rule and in the words
 * the interpreter uses.
 */

#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

extern long long corvid_alloc_count;
extern long long corvid_release_count;
extern long long corvid_retain_call_count;
extern long long corvid_release_call_count;
extern long long corvid_safepoint_count;
/* Set by corvid_init based on CORVID_GC_TRIGGER env var.
 * alloc.c reads this to decide when to auto-collect. */
extern long long corvid_gc_trigger_threshold;

/* Verifier mode, set by corvid_init based on
 * CORVID_GC_VERIFY env var. 0=off, 1=warn, 2=abort. verify.c reads
 * this at every GC cycle. */
extern int corvid_gc_verify_mode;
extern long long corvid_gc_verify_drift_count;
extern long long corvid_gc_trigger_log_length(void);
extern uint64_t corvid_stack_maps_entry_count(void);
extern uint64_t corvid_bench_approval_wait_ns(void);
extern uint64_t corvid_bench_prompt_wait_ns(void);
extern uint64_t corvid_bench_tool_wait_ns(void);
extern uint64_t corvid_bench_prompt_render_ns(void);
extern uint64_t corvid_bench_json_bridge_ns(void);
extern uint64_t corvid_bench_mock_dispatch_ns(void);
extern uint64_t corvid_bench_trace_overhead_ns(void);
extern uint64_t corvid_bench_rc_release_ns(void);
extern uint64_t corvid_gc_total_ns(void);
extern uint64_t corvid_gc_mark_count(void);
extern uint64_t corvid_gc_sweep_count(void);
extern uint64_t corvid_gc_cycle_reclaimed_count(void);
extern long long corvid_live_object_peak(void);
extern void corvid_reset_live_object_peak(void);

static long long corvid_bench_allocs_before = 0;
static long long corvid_bench_releases_before = 0;
static long long corvid_bench_retain_calls_before = 0;
static long long corvid_bench_release_calls_before = 0;
static long long corvid_bench_gc_trigger_count_before = 0;
static long long corvid_bench_safepoint_count_before = 0;
static uint64_t corvid_bench_stack_map_entry_count_before = 0;
static long long corvid_bench_verify_drift_count_before = 0;
static uint64_t corvid_bench_approval_wait_ns_before = 0;
static uint64_t corvid_bench_prompt_wait_ns_before = 0;
static uint64_t corvid_bench_tool_wait_ns_before = 0;
static uint64_t corvid_bench_prompt_render_ns_before = 0;
static uint64_t corvid_bench_json_bridge_ns_before = 0;
static uint64_t corvid_bench_mock_dispatch_ns_before = 0;
static uint64_t corvid_bench_trace_overhead_ns_before = 0;
static uint64_t corvid_bench_rc_release_ns_before = 0;
static uint64_t corvid_bench_gc_total_ns_before = 0;
static uint64_t corvid_bench_gc_mark_count_before = 0;
static uint64_t corvid_bench_gc_sweep_count_before = 0;
static uint64_t corvid_bench_gc_cycle_reclaimed_before = 0;
static uint64_t corvid_bench_trial_init_ns_total = 0;
static uint64_t corvid_bench_trial_init_ns_before = 0;
static double corvid_bench_trial_start_ms = 0.0;

static uint64_t corvid_now_ns(void) {
    struct timespec ts;
    timespec_get(&ts, TIME_UTC);
    return ((uint64_t)ts.tv_sec * 1000000000ULL) + (uint64_t)ts.tv_nsec;
}

static int corvid_profile_runtime_enabled(void) {
    return getenv("CORVID_PROFILE_RUNTIME") != NULL ? 1 : 0;
}

static double corvid_now_ms(void) {
    struct timespec ts;
    timespec_get(&ts, TIME_UTC);
    return ((double)ts.tv_sec * 1000.0) + ((double)ts.tv_nsec / 1000000.0);
}

/* ---- exit-time leak + RC-op counters (registered via corvid_init) --- */

void corvid_on_exit(void) {
    if (getenv("CORVID_DEBUG_ALLOC")) {
        fprintf(stderr,
                "ALLOCS=%lld\nRELEASES=%lld\nRETAIN_CALLS=%lld\nRELEASE_CALLS=%lld\n",
                corvid_alloc_count,
                corvid_release_count,
                corvid_retain_call_count,
                corvid_release_call_count);
    }
    /* If the verifier ran and caught drift, surface
     * the total at exit even under warn mode so CI can pick it up. */
    if (corvid_gc_verify_mode != 0 && corvid_gc_verify_drift_count > 0) {
        fprintf(stderr,
                "CORVID_GC_VERIFY: %lld total drift report(s) this run\n",
                corvid_gc_verify_drift_count);
    }
    if (getenv("CORVID_PROFILE_RUNTIME")) {
        fprintf(stderr,
                "CORVID_PROFILE_RUNTIME={\"allocs\":%lld,\"releases\":%lld,\"retain_calls\":%lld,\"release_calls\":%lld,\"gc_trigger_count\":%lld,\"safepoint_count\":%lld,\"stack_map_entry_count\":%llu,\"verify_drift_count\":%lld}\n",
                corvid_alloc_count,
                corvid_release_count,
                corvid_retain_call_count,
                corvid_release_call_count,
                corvid_gc_trigger_log_length(),
                corvid_safepoint_count,
                (unsigned long long)corvid_stack_maps_entry_count(),
                corvid_gc_verify_drift_count);
    }
}

extern void corvid_stack_maps_dump(void);
extern int corvid_stack_maps_dump_requested;

/* Called as the first instruction of generated main. Registers the
 * exit handler so leak counters get printed regardless of how main
 * eventually returns. Also dumps the stack-map table
 * when CORVID_DEBUG_STACK_MAPS is set, so the integration test can
 * inspect what codegen emitted.
 */
void corvid_init(void) {
#ifdef _WIN32
    /* A program's output is the bytes it wrote, the same on every
     * platform and on both engines. On Windows the C library opens
     * standard output and standard error in text mode, which writes
     * every "\n" as "\r\n", those inside the program's own text too;
     * the interpreter, and the Rust half of this runtime, write "\n".
     * Binary mode writes what was given. Nothing has been written yet:
     * this is the first call of the generated main. */
    _setmode(_fileno(stdout), _O_BINARY);
    _setmode(_fileno(stderr), _O_BINARY);
#endif
    atexit(corvid_on_exit);
    /* Dump-on-start if requested. The flag is a simple
     * int (not a getenv call here) so stack_maps.o doesn't need
     * getenv, keeping the minimal-CRT test link simple. */
    corvid_stack_maps_dump_requested =
        (getenv("CORVID_DEBUG_STACK_MAPS") != NULL) ? 1 : 0;
    if (corvid_stack_maps_dump_requested) {
        corvid_stack_maps_dump();
    }
    /* Parse CORVID_GC_TRIGGER here rather than in
     * alloc.c; keeps strtoll/getenv out of alloc.o so the minimal-
     * CRT tests (ffi_bridge_smoke) can link corvid_c_runtime without
     * dragging in full stdlib. Default: 10_000 allocations between
     * automatic GC cycles. Set to 0 to disable auto-GC. */
    const char* v = getenv("CORVID_GC_TRIGGER");
    if (v != NULL) {
        char* end = NULL;
        long long n = strtoll(v, &end, 10);
        corvid_gc_trigger_threshold = (n >= 0 && end != v) ? n : 10000;
    } else {
        corvid_gc_trigger_threshold = 10000;
    }

    /* Verifier mode. off|warn|abort. */
    const char* vv = getenv("CORVID_GC_VERIFY");
    if (vv != NULL) {
        if (strcmp(vv, "warn") == 0 || strcmp(vv, "1") == 0) {
            corvid_gc_verify_mode = 1;
        } else if (strcmp(vv, "abort") == 0 || strcmp(vv, "2") == 0) {
            corvid_gc_verify_mode = 2;
        } else {
            corvid_gc_verify_mode = 0;
        }
    }
}

/* ---- print helpers ----------------------------------------------- */

void corvid_print_i64(long long v) {
    printf("%lld\n", v);
    fflush(stdout);
}

void corvid_print_bool(long long v) {
    /* Treat any non-zero as true. The codegen passes 0 or 1; this
     * matches what users expect at the command line. */
    printf("%s\n", v ? "true" : "false");
    fflush(stdout);
}

/* Print a Corvid String — descriptor at offset 0 = bytes_ptr,
 * offset 8 = length. */
void corvid_print_string(void* descriptor) {
    if (descriptor == NULL) {
        printf("\n");
        fflush(stdout);
        return;
    }
    long long* desc = (long long*)descriptor;
    const char* bytes = (const char*)(intptr_t)desc[0];
    long long length = desc[1];
    if (length > 0 && bytes != NULL) {
        fwrite(bytes, 1, (size_t)length, stdout);
    }
    fputc('\n', stdout);
    fflush(stdout);
}

/* A `Float` as text for people, `float.to_string()`'s form from the
 * runtime's `number_text`, so a native result prints exactly as the
 * interpreter prints it, at any length (`1e300` is 301 digits). */
extern void* corvid_float_to_string(double value);
extern void corvid_release(void* payload);

void corvid_print_f64(double v) {
    void* text = corvid_float_to_string(v);
    corvid_print_string(text);
    corvid_release(text);
}

long long corvid_bench_server_enabled(void) {
    const char* v = getenv("CORVID_BENCH_SERVER");
    return (v != NULL && strcmp(v, "1") == 0) ? 1 : 0;
}

long long corvid_bench_next_trial(void) {
    char buf[128];
    if (fgets(buf, sizeof(buf), stdin) == NULL) {
        return 0;
    }
    char* end = NULL;
    long long trial_idx = strtoll(buf, &end, 10);
    uint64_t init_start_ns = corvid_profile_runtime_enabled() ? corvid_now_ns() : 0;
    corvid_bench_allocs_before = corvid_alloc_count;
    corvid_bench_releases_before = corvid_release_count;
    corvid_bench_retain_calls_before = corvid_retain_call_count;
    corvid_bench_release_calls_before = corvid_release_call_count;
    corvid_bench_gc_trigger_count_before = corvid_gc_trigger_log_length();
    corvid_bench_safepoint_count_before = corvid_safepoint_count;
    corvid_bench_stack_map_entry_count_before = corvid_stack_maps_entry_count();
    corvid_bench_verify_drift_count_before = corvid_gc_verify_drift_count;
    corvid_bench_approval_wait_ns_before = corvid_bench_approval_wait_ns();
    corvid_bench_prompt_wait_ns_before = corvid_bench_prompt_wait_ns();
    corvid_bench_tool_wait_ns_before = corvid_bench_tool_wait_ns();
    corvid_bench_prompt_render_ns_before = corvid_bench_prompt_render_ns();
    corvid_bench_json_bridge_ns_before = corvid_bench_json_bridge_ns();
    corvid_bench_mock_dispatch_ns_before = corvid_bench_mock_dispatch_ns();
    corvid_bench_trace_overhead_ns_before = corvid_bench_trace_overhead_ns();
    corvid_bench_rc_release_ns_before = corvid_bench_rc_release_ns();
    corvid_bench_gc_total_ns_before = corvid_gc_total_ns();
    corvid_bench_gc_mark_count_before = corvid_gc_mark_count();
    corvid_bench_gc_sweep_count_before = corvid_gc_sweep_count();
    corvid_bench_gc_cycle_reclaimed_before = corvid_gc_cycle_reclaimed_count();
    corvid_reset_live_object_peak();
    if (init_start_ns != 0) {
        corvid_bench_trial_init_ns_total += corvid_now_ns() - init_start_ns;
    }
    corvid_bench_trial_init_ns_before = corvid_bench_trial_init_ns_total;
    corvid_bench_trial_start_ms = corvid_now_ms();
    return trial_idx > 0 ? trial_idx : 0;
}

void corvid_bench_finish_trial(long long trial_idx) {
    double trial_wall_ms = corvid_now_ms() - corvid_bench_trial_start_ms;
    double approval_wait_ms =
        (double)(corvid_bench_approval_wait_ns() - corvid_bench_approval_wait_ns_before)
        / 1000000.0;
    double prompt_wait_ms =
        (double)(corvid_bench_prompt_wait_ns() - corvid_bench_prompt_wait_ns_before)
        / 1000000.0;
    double tool_wait_ms =
        (double)(corvid_bench_tool_wait_ns() - corvid_bench_tool_wait_ns_before)
        / 1000000.0;
    double prompt_render_ms =
        (double)(corvid_bench_prompt_render_ns() - corvid_bench_prompt_render_ns_before)
        / 1000000.0;
    double json_bridge_ms =
        (double)(corvid_bench_json_bridge_ns() - corvid_bench_json_bridge_ns_before)
        / 1000000.0;
    double mock_dispatch_ms =
        (double)(corvid_bench_mock_dispatch_ns() - corvid_bench_mock_dispatch_ns_before)
        / 1000000.0;
    double trace_overhead_ms =
        (double)(corvid_bench_trace_overhead_ns() - corvid_bench_trace_overhead_ns_before)
        / 1000000.0;
    double rc_release_time_ms =
        (double)(corvid_bench_rc_release_ns() - corvid_bench_rc_release_ns_before)
        / 1000000.0;
    double trial_init_ms =
        (double)(corvid_bench_trial_init_ns_total - corvid_bench_trial_init_ns_before)
        / 1000000.0;
    double gc_total_ms =
        (double)(corvid_gc_total_ns() - corvid_bench_gc_total_ns_before) / 1000000.0;
    fprintf(stderr,
            "CORVID_BENCH_TRIAL={\"trial_idx\":%lld,\"trial_wall_ms\":%.6f,\"allocs\":%lld,\"releases\":%lld,\"retain_calls\":%lld,\"release_calls\":%lld,\"gc_trigger_count\":%lld,\"gc_total_ms\":%.6f,\"gc_mark_count\":%llu,\"gc_sweep_count\":%llu,\"gc_cycle_count\":%llu,\"live_peak_objects\":%lld,\"safepoint_count\":%lld,\"stack_map_entry_count\":%llu,\"verify_drift_count\":%lld,\"approval_wait_actual_ms\":%.6f,\"prompt_wait_actual_ms\":%.6f,\"tool_wait_actual_ms\":%.6f,\"prompt_render_ms\":%.6f,\"json_bridge_ms\":%.6f,\"mock_llm_dispatch_ms\":%.6f,\"trial_init_ms\":%.6f,\"trace_overhead_ms\":%.6f,\"rc_release_time_ms\":%.6f}\n",
            trial_idx,
            trial_wall_ms,
            corvid_alloc_count - corvid_bench_allocs_before,
            corvid_release_count - corvid_bench_releases_before,
            corvid_retain_call_count - corvid_bench_retain_calls_before,
            corvid_release_call_count - corvid_bench_release_calls_before,
            corvid_gc_trigger_log_length() - corvid_bench_gc_trigger_count_before,
            gc_total_ms,
            (unsigned long long)(corvid_gc_mark_count() - corvid_bench_gc_mark_count_before),
            (unsigned long long)(corvid_gc_sweep_count() - corvid_bench_gc_sweep_count_before),
            (unsigned long long)(corvid_gc_cycle_reclaimed_count()
                                 - corvid_bench_gc_cycle_reclaimed_before),
            corvid_live_object_peak(),
            corvid_safepoint_count - corvid_bench_safepoint_count_before,
            (unsigned long long)(corvid_stack_maps_entry_count()
                                 - corvid_bench_stack_map_entry_count_before),
            corvid_gc_verify_drift_count - corvid_bench_verify_drift_count_before,
            approval_wait_ms,
            prompt_wait_ms,
            tool_wait_ms,
            prompt_render_ms,
            json_bridge_ms,
            mock_dispatch_ms,
            trial_init_ms,
            trace_overhead_ms,
            rc_release_time_ms);
    fflush(stderr);
}
