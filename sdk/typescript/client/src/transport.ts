// The generic Corvid transport (slice 51l).
//
// A client reaches the backend through declared actions
// (`POST /actions/<name>`), routes, live subscriptions and the sign-in
// surface. There is no call for a public agent: no server answers one,
// and serving one would open an agent no source declared callable.
//
// One `CorvidClient` instance is shared by all generated methods. It
// owns every cross-cutting concern the moat depends on â€” session
// cookies, typed errors, the SSE event protocol, and cursor pagination
// â€” so the generated per-app code stays a thin, typed veneer over this
// audited surface. Nothing here is regenerated per app.

import { withCsrf } from "./csrf.js";
import { CorvidError } from "./errors.js";
import { callOnLivePage } from "./live-actions.js";
import { connectionForPage, type LiveConnection, type LiveObserver } from "./live-connection.js";
import { type RouteEvent, type RouteFailure, type RouteStream } from "./events.js";
import { jsonText } from "./json-text.js";
import { type Page, paginate } from "./pagination.js";
import { isReturnedError, multipartFile, prepareRoute, type ReturnedErrorStatus, type RouteShape } from "./route-request.js";
export type { ReturnedErrorStatus, RouteShape } from "./route-request.js";
import { readSseEvents } from "./sse.js";

/**
 * An action call a reviewer must approve first. Poll `poll` for the
 * decision; approving runs the action.
 */
export interface ApprovalPending {
  readonly kind: "approval_pending";
  readonly approvalId: string;
  readonly poll: string;
}

/** What one call of an action carries beside its input. */
export interface ActionCall {
  /**
   * Names this attempt, so that the action runs once however often the
   * call is sent: 1 to 255 visible characters, such as
   * `crypto.randomUUID()`. Make one for each thing the person asked for,
   * and give the same one when you send that call again; both calls get
   * the first one's answer.
   */
  retryKey?: string;
}

export interface CorvidClientOptions {
  /** Base URL of the Corvid backend, e.g. `https://api.example.com`. */
  baseUrl: string;
  /** Extra headers to send on every request. */
  headers?: Record<string, string>;
  /** Override the global fetch (for tests / non-browser runtimes). */
  fetch?: typeof fetch;
}

export class CorvidClient {
  private live?: LiveConnection;
  private readonly baseUrl: string;
  private readonly headers: Record<string, string>;
  private readonly usePageTransport: boolean;
  private readonly doFetch: typeof fetch;

  constructor(options: CorvidClientOptions) {
    this.baseUrl = options.baseUrl.replace(/\/+$/, "");
    this.headers = options.headers ?? {};
    this.usePageTransport = !options.fetch && Object.keys(this.headers).length === 0;
    this.doFetch = options.fetch ?? fetch.bind(globalThis);
  }

  /** Subscribe with a concrete route path and its ordered table key fields.
   * The returned function releases this subscription and is safe to call twice. */
  subscribe<Row extends object>(
    path: string, keyFields: readonly (keyof Row)[], observer: LiveObserver<Row>,
  ): () => void {
    this.live ??= connectionForPage(this.baseUrl);
    return this.live.subscribe(path, keyFields, observer, CorvidError);
  }

  /**
   * Call a declared `action` at `POST /actions/<name>` with its input:
   * the record itself when the action takes one, otherwise an object
   * with one field per parameter. An action that declares `@approval`
   * answers `202` while a reviewer decides, which resolves to an
   * `ApprovalPending`. An action that declares a `Result` answers a
   * returned `Err` with `returnedErrorStatus` (`422`, or `409` for a
   * conflict, or each status a case of the error names, from the
   * application contract), which resolves to that
   * `Err`, as the action returned it. Every other non-2xx answer throws
   * `CorvidError`. `options.retryKey` is for an action whose contract has a
   * `retry_key`; the server refuses a key for any other.
   */
  async action<T>(name: string, input: unknown, returnedErrorStatus?: ReturnedErrorStatus, options: ActionCall = {}): Promise<T | ApprovalPending> {
    const { retryKey } = options;
    const body = jsonText(input ?? {});
    // A page's live connection has no place for a key, so a call with one is
    // a request of its own. An empty key is sent too, and the server refuses
    // it: the caller must not believe the call is protected when it is not.
    const key: Record<string, string> = retryKey === undefined ? {} : { "Idempotency-Key": retryKey };
    const call = this.usePageTransport && retryKey === undefined ? callOnLivePage(this.baseUrl, name, { json: input ?? {} }) : undefined;
    const res = await (call ?? this.doFetch(`${this.baseUrl}/actions/${encodeURIComponent(name)}`, {
      method: "POST",
      credentials: "include",
      headers: withCsrf("POST", { "content-type": "application/json", ...this.headers, ...key }),
      body,
    }));
    if (res.status === 202) return pendingApproval(res);
    return this.parse<T>(res, returnedErrorStatus);
  }

  /**
   * A typed low-level request against a declared route. For a route that
   * answers a `Result`, pass the status its returned `Err` is answered with
   * (`422`, or `409` for a conflict), or a list when cases of the error name
   * statuses of their own, to receive that `Err`; without it, the `Err` is thrown
   * as a `CorvidError`. A generated `api.route` passes it for you.
   */
  async request<T>(method: string, path: string, body?: unknown, signal?: AbortSignal,
                   returnedErrorStatus?: ReturnedErrorStatus): Promise<T> {
    const res = await this.doFetch(`${this.baseUrl}${path}`, {
      method,
      credentials: "include",
      headers: withCsrf(method, body === undefined ? { ...this.headers } : { "content-type": "application/json", ...this.headers }),
      signal,
      body: body === undefined ? undefined : jsonText(body),
    });
    return this.parse<T>(res, returnedErrorStatus);
  }

  /** Iterate over items from a concrete stream URL. */
  routeStream<Item>(path: string, signal?: AbortSignal): AsyncGenerator<Item>;
  /**
   * Call a declared route that returns `Stream<Item>`. `route` is the
   * method and contract path, as in `"GET /boards/{board}/feed"`, and
   * `args` follow `shape`. Generated `Api.route` calls this. A path value
   * that cannot be sent exactly throws here, before any request.
   */
  routeStream<Item>(route: string, shape: RouteShape, args: readonly unknown[]): RouteStream<Item>;
  routeStream<Item>(
    route: string, ...call: [signal?: AbortSignal] | [shape: RouteShape, args: readonly unknown[]]
  ): AsyncGenerator<Item> | RouteStream<Item> {
    if (call.length !== 2) {
      return routeItems(this.readRouteEvents<Item>(route, { method: "GET", signal: call[0] }));
    }
    const { path, init } = prepareRoute(route, call[0], call[1], this.headers);
    return this.eventStream<Item>(path, init);
  }

  /** Dispatch a generated call using the response format declared by its route. */
  route<T>(route: string, shape: RouteShape, args: readonly unknown[]): Promise<T | ApprovalPending> | RouteStream<T> {
    if (shape.response === "stream") return this.routeStream<T>(route, shape, args);
    return this.requestRoute<T>(route, shape, args);
  }

  private async requestRoute<T>(route: string, shape: RouteShape, args: readonly unknown[]): Promise<T | ApprovalPending> {
    const { path, init } = prepareRoute(route, shape, args, this.headers);
    const response = await this.doFetch(this.baseUrl + path, init);
    if (response.status === 202) return pendingApproval(response);
    if (shape.response === "html" && response.ok) return (await response.text()) as T;
    return this.parse<T>(response, shape.returnedErrorStatus);
  }

  private eventStream<Item>(path: string, init: RequestInit): RouteStream<Item> {
    const controller = new AbortController();
    const gen = this.readRouteEvents<Item>(path, { ...init, signal: controller.signal });
    return {
      [Symbol.asyncIterator]: () => gen,
      cancel: () => controller.abort(),
      async result(): Promise<null> {
        for await (const event of gen) {
          if (event.kind === "completed") return null;
          throwRouteFailure(event);
        }
        throw new CorvidError(0, null, "the stream ended without a terminal event");
      },
    };
  }

  actionStream<Item>(name: string, input: unknown): RouteStream<Item> {
    const headers = { accept: "text/event-stream", "content-type": "application/json", ...this.headers };
    const url = `/actions/${encodeURIComponent(name)}`;
    return this.eventStream<Item>(url, { method: "POST", headers: withCsrf("POST", headers), body: jsonText(input ?? {}) });
  }

  private async *readRouteEvents<Item>(path: string, init: RequestInit): AsyncGenerator<RouteEvent<Item>> {
    let res: Response;
    try {
      res = await this.doFetch(this.baseUrl + path, {
        ...init, credentials: "include", headers: init.headers ?? { accept: "text/event-stream", ...this.headers },
      });
    } catch {
      init.signal?.throwIfAborted();
      yield { kind: "interrupted" };
      return;
    }
    if (!res.ok || !res.body) {
      throw new CorvidError(res.status, await safeJson(res), "stream failed to open");
    }
    try {
      for await (const { event, data } of readSseEvents(res.body, true)) {
        init.signal?.throwIfAborted();
        if (event === "chunk") {
          yield { kind: "chunk", value: data as Item };
        } else if (event === "completed") {
          yield { kind: "completed", value: null };
          return;
        } else if (event === "failed") {
          yield { kind: "failed", error: routeFailure(data) };
          return;
        }
      }
    } catch {
      // A malformed frame or a broken reader interrupts the stream.
    }
    init.signal?.throwIfAborted();
    yield { kind: "interrupted" };
  }

  /**
   * Send a file to a multipart POST route. Progress counts multipart body
   * bytes. `returnedErrorStatus` is as for `request`.
   */
  upload<T>(path: string, file: File, onProgress: (loaded: number, total?: number) => void,
            signal?: AbortSignal, returnedErrorStatus?: ReturnedErrorStatus): Promise<T> {
    return new Promise((resolve, reject) => {
      signal?.throwIfAborted();
      const xhr = new XMLHttpRequest();
      xhr.open("POST", this.baseUrl + path);
      xhr.withCredentials = true;
      for (const [name, value] of Object.entries(withCsrf("POST", this.headers))) {
        if (name.toLowerCase() !== "content-type") xhr.setRequestHeader(name, value);
      }
      const abort = () => xhr.abort();
      xhr.upload.onprogress = event => onProgress(event.loaded, event.lengthComputable ? event.total : undefined);
      xhr.onerror = () => reject(new CorvidError(0, null, "Upload connection failed"));
      xhr.onabort = () => reject(signal?.reason ?? new DOMException("Upload cancelled", "AbortError"));
      xhr.onload = () => {
        const response = new Response(xhr.responseText || null, { status: xhr.status });
        resolve(this.parse<T>(response, returnedErrorStatus));
      };
      xhr.onloadend = () => signal?.removeEventListener("abort", abort);
      xhr.send(multipartFile(file));
      signal?.addEventListener("abort", abort, { once: true });
    });
  }

  /** Walk a cursor-paginated route to exhaustion. */
  paginate<Item>(path: string): AsyncGenerator<Item> {
    return paginate<Item>((cursor) => {
      const q = cursor ? `${path}${path.includes("?") ? "&" : "?"}cursor=${encodeURIComponent(cursor)}` : path;
      return this.request<Page<Item>>("GET", q);
    });
  }

  // ---- auth / session (slice 51h) ----

  /** Redirect the browser to begin sign-in with a provider. */
  login(provider: string): void {
    globalThis.location.href = `${this.baseUrl}/auth/${encodeURIComponent(provider)}/login`;
  }

  /** Fetch the current authenticated actor (or throw 401). */
  session(): Promise<unknown> {
    return this.request("GET", "/auth/session");
  }

  /** Revoke the session and clear the cookie. */
  async logout(): Promise<void> {
    await this.request<void>("POST", "/auth/logout");
  }

  /**
   * The value of a `2xx` answer, or the `Err` a call returned when it is
   * answered with `returnedErrorStatus` and its body is that `Err`. Any
   * other answer throws `CorvidError`.
   */
  private async parse<T>(res: Response, returnedErrorStatus?: ReturnedErrorStatus): Promise<T> {
    if (!res.ok) {
      const body = await safeJson(res);
      if (isReturnedError(res.status, body, returnedErrorStatus)) {
        return body as T;
      }
      throw new CorvidError(res.status, body);
    }
    return (await res.json()) as T;
  }
}

async function* routeItems<Item>(events: AsyncIterable<RouteEvent<Item>>): AsyncGenerator<Item> {
  for await (const event of events) {
    if (event.kind === "chunk") yield event.value;
    else throwRouteFailure(event);
  }
}

function throwRouteFailure(event: RouteEvent<unknown>): void {
  if (event.kind === "failed") throw new CorvidError(200, event.error, event.error.detail);
  if (event.kind === "interrupted") {
    throw new CorvidError(0, null, "the connection was lost before the stream completed");
  }
}

async function safeJson(res: Response): Promise<unknown> {
  try {
    return await res.json();
  } catch {
    return null;
  }
}

/** A `failed` event's data; a malformed one still yields a safe sentence. */
function routeFailure(data: unknown): RouteFailure {
  const failure = (data ?? {}) as Partial<RouteFailure>;
  return {
    error: typeof failure.error === "string" ? failure.error : "handler_failed",
    detail: typeof failure.detail === "string" ? failure.detail : "the server stopped the stream",
  };
}

async function pendingApproval(response: Response): Promise<ApprovalPending> {
  const payload = await safeJson(response) as { approval_id?: unknown; poll?: unknown } | null;
  if (typeof payload?.approval_id !== "string" || typeof payload.poll !== "string") {
    throw new CorvidError(response.status, payload, "Invalid pending approval response");
  }
  return { kind: "approval_pending", approvalId: payload.approval_id, poll: payload.poll };
}
