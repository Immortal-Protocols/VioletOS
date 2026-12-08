// Host-runnable Worker entry point. Production supplies the trusted adapters.
// A workspace owns one bundle. The verified app and subject scope its data API.
export function createGateway({ resolveApp, authenticate, admit, invoke }) {
  return {
    async fetch(request) {
      const url = new URL(request.url);
      const host = /^([a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)\.apps\.chariots\.sh$/.exec(url.host);
      if (url.protocol !== "https:" || !host) return new Response(null, { status: 404 });

      const app = await resolveApp(host[1]);
      if (!app) return new Response(null, { status: 404 });

      // authenticate must verify signature, expiry, app audience and scope.
      const caller = await authenticate(request, app);
      if (!caller) return new Response(null, { status: 401 });

      // The workspace actor atomically charges one request and pins its release.
      const admission = await admit(app, caller);
      if (!admission.allowed) {
        return new Response(null, {
          status: admission.status,
          headers: admission.resetAt ? { "Retry-After": admission.resetAt.toUTCString() } : {},
        });
      }
      return invoke({
        app, caller, release: admission.release,
        method: request.method, path: url.pathname + url.search, body: request.body,
      });
    },
  };
}
