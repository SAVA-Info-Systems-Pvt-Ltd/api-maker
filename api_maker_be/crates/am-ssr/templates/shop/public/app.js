// A script of the shop, sent as it is. The CSP runs the scripts of the website itself ; Bootstrap (libraries.json)
// does the menus and the alerts.

// The count of the cart in the header, from the cookie of the cart (it holds slugs and quantities, no secret) : the
// pages themselves stay the same for every anonymous visitor, so the server keeps them.
(() => {
    const badge = document.querySelector('[data-cart-count]');
    if (!badge) return;
    const cookie = document.cookie.split('; ').find((pair) => pair.startsWith('cart='));
    let count = 0;
    try {
        const lines = JSON.parse(decodeURIComponent(cookie ? cookie.slice(5) : '[]'));
        for (const line of Array.isArray(lines) ? lines : []) count += Number(line.q) || 0;
    } catch {
        count = 0;
    }
    if (count > 0) {
        badge.textContent = String(count);
        badge.hidden = false;
    }
})();
