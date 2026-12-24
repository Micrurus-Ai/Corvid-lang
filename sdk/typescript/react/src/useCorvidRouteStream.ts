import { useCallback, useEffect, useRef, useState } from "react";
import { CorvidError, type RouteEvent, type RouteFailure, type RouteStream } from "@corvid-lang/client";

type Status = "idle" | "streaming" | "completed" | "failed" | "interrupted" | "cancelled";

interface RouteStreamState<Item> {
  chunks: Item[];
  status: Status;
  error: RouteFailure | CorvidError | null;
}

export interface RouteStreamHandle<Args extends unknown[], Item> extends RouteStreamState<Item> {
  start(...args: Args): Promise<void>;
  cancel(): void;
  /** Starts a fresh request with the same arguments. Available only after interruption. */
  retry: (() => Promise<void>) | null;
}

/** Read a generated route or action stream only when the caller explicitly starts it. */
export function useCorvidRouteStream<Args extends unknown[], Item>(
  open: (...args: Args) => RouteStream<Item>,
): RouteStreamHandle<Args, Item> {
  const [state, setState] = useState<RouteStreamState<Item>>({ status: "idle", chunks: [], error: null });
  const mounted = useRef(true);
  const active = useRef<{ close(): void } | null>(null);
  const interrupted = useRef<(() => Promise<void>) | null>(null);

  const close = useCallback(() => {
    const request = active.current;
    active.current = null;
    request?.close();
  }, []);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      interrupted.current = null;
      close();
    };
  }, [close]);

  const cancel = useCallback(() => {
    if (!active.current) return;
    close();
    setState(s => ({ ...s, status: "cancelled" }));
  }, [close]);

  const start = useCallback(async function start(...args: Args): Promise<void> {
    if (!mounted.current) return;
    close();
    interrupted.current = null;
    let stream: RouteStream<Item> | undefined;
    let iterator: AsyncIterator<RouteEvent<Item>> | undefined;
    const request = {
      close() {
        stream?.cancel?.();
        // Also release a custom iterator if its producer supports early return.
        if (iterator?.return) void Promise.resolve(iterator.return()).catch(() => {});
      },
    };
    active.current = request;
    setState({ status: "streaming", chunks: [], error: null });

    try {
      stream = open(...args);
      iterator = stream[Symbol.asyncIterator]();
      while (active.current === request) {
        const next = await iterator.next();
        if (active.current !== request) return;
        const event = next.done ? { kind: "interrupted" as const } : next.value;
        if (event.kind === "chunk") {
          setState(s => ({ ...s, chunks: [...s.chunks, event.value] }));
          continue;
        }
        if (event.kind === "interrupted") {
          const retry = async () => {
            if (interrupted.current === retry) await start(...args);
          };
          interrupted.current = retry;
        }
        setState(s => ({ ...s, status: event.kind, error: event.kind === "failed" ? event.error : null }));
        return;
      }
    } catch (err) {
      if (active.current !== request) return;
      const error = err instanceof CorvidError ? err : new CorvidError(0, err, String(err));
      setState(s => ({ ...s, status: "failed", error }));
    } finally {
      if (active.current === request) {
        active.current = null;
        await iterator?.return?.();
      }
    }
  }, [open, close]);

  return { ...state, start, cancel, retry: state.status === "interrupted" ? interrupted.current : null };
}
