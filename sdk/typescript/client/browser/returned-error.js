// Whether a JSON answer is an error the action or route ran and returned:
// `{"tag": "err", "err": ...}`. Its status is the error type's (`422`, or
// `409` for a conflict) or the status its case names (`@status(404)`), so
// a page reads the body, never the status, to tell it from the server's
// own refusals, which have no such tag. The typed client's
// `isReturnedError` (`src/route-request.ts`) is the same rule.
export function isReturnedError(body) {
    return body !== null && typeof body === "object" && body.tag === "err" && "err" in body;
}
