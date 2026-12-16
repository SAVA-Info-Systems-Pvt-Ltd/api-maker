// A script of the app, sent as it is.

// htmx sends the CSRF token of the page with the requests which change something : the server refuses them without
// it. `window.__AM_SSR__` is written into every page by the server.
document.addEventListener('htmx:configRequest', (event) => {
    if (window.__AM_SSR__) event.detail.headers['x-csrf-token'] = window.__AM_SSR__.csrf;
});
