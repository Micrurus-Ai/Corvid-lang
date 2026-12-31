// Typed errors for a Corvid application (slice 51l).
//
// An error a route or an action returns from its declared `Result` is
// not thrown: the generated call resolves to that `Err`, typed, and the
// caller matches on it. A `CorvidError` is every other refusal: input
// that does not fit, a caller who may not, a failure. It carries the HTTP
// status and the parsed body.
export class CorvidError extends Error {
    status;
    body;
    /**
     * @param status HTTP status code.
     * @param body Parsed error body, if the response was JSON.
     */
    constructor(status, body, message) {
        super(message ?? `Corvid request failed with status ${status}`);
        this.status = status;
        this.body = body;
        this.name = "CorvidError";
    }
    /**
     * Each value the server refused, with the sentence to show beside its
     * field, whether the request was refused before the action ran or the
     * action itself returned a `Refused`. Empty for any other error.
     */
    get refused() {
        const listed = this.body && typeof this.body === "object" ? this.body.refused : undefined;
        return Array.isArray(listed) ? listed : [];
    }
    /** The variant tag of a typed error enum body, when present. */
    get tag() {
        if (this.body && typeof this.body === "object" && "tag" in this.body) {
            return String(this.body.tag);
        }
        return undefined;
    }
}
