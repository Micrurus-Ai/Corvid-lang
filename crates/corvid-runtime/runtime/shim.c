/* Corvid AOT runtime shim.
 *
 * `main` is no longer here — the codegen emits its own
 * `main(int argc, char** argv)` per program (signature-aware, with
 * argv decoding + result printing tailored to the entry agent's
 * type). This file shrinks to:
 *
 *   - `corvid_sleep_ms`. The handler a failed arithmetic operation
 *     stops the program through, `corvid_runtime_fail(kind, place)`, is
 *     in the Rust runtime (`ffi_bridge/outage.rs`), beside the table of
 *     causes a library uses too.
 *
 * Leak-counter printing moved to `runtime/entry.c`'s `corvid_on_exit`,
 * registered by the generated main via `corvid_init` → `atexit(...)`.
 */

#if !defined(_MSC_VER)
#define _POSIX_C_SOURCE 200809L
#endif

#include <stdio.h>
#include <stdlib.h>
#if defined(_MSC_VER)
#include <windows.h>
#else
#include <time.h>
#endif

void corvid_sleep_ms(long long ms) {
    if (ms <= 0) {
        return;
    }
#if defined(_MSC_VER)
    Sleep((DWORD)ms);
#else
    struct timespec ts;
    ts.tv_sec = (time_t)(ms / 1000);
    ts.tv_nsec = (long)((ms % 1000) * 1000000LL);
    nanosleep(&ts, NULL);
#endif
}
