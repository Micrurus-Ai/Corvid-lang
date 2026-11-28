/** The readable companion cookie for Corvid's double-submit CSRF check. */
export function csrfToken(): string | undefined {
  const cookies = typeof document === "undefined" ? "" : document.cookie;
  const token = cookies
    .split("; ")
    .find((cookie) => cookie.startsWith("corvid_csrf="))
    ?.slice("corvid_csrf=".length);
  return token ? decodeURIComponent(token) : undefined;
}

/**
 * A state-changing request carries the session's CSRF token: the server
 * requires the `X-CSRF-Token` header to match the readable `corvid_csrf`
 * cookie for every cookie-authenticated POST, PUT, PATCH and DELETE.
 * Outside a browser, or before sign-in, there is no cookie to copy.
 */
export function withCsrf(method: string, headers: Record<string, string>): Record<string, string> {
  if (["GET", "HEAD", "OPTIONS"].includes(method.toUpperCase())) return headers;
  const token = csrfToken();
  return token ? { "x-csrf-token": token, ...headers } : headers;
}
