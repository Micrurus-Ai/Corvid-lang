// Typed errors for a Corvid application (slice 51l).
//
// An error a route or an action returns from its declared `Result` is
// not thrown: the generated call resolves to that `Err`, typed, and the
// caller matches on it. A `CorvidError` is every other refusal: input
// that does not fit, a caller who may not, a failure. It carries the HTTP
// status and the parsed body.

export class CorvidError extends Error {
  /**
   * @param status HTTP status code.
   * @param body Parsed error body, if the response was JSON.
   */
  constructor(
    readonly status: number,
    readonly body: unknown,
    message?: string,
  ) {
    super(message ?? `Corvid request failed with status ${status}`);
    this.name = "CorvidError";
  }

  /** The variant tag of a typed error enum body, when present. */
  get tag(): string | undefined {
    if (this.body && typeof this.body === "object" && "tag" in this.body) {
      return String((this.body as { tag: unknown }).tag);
    }
    return undefined;
  }
}
