// A script of the website, sent as it is : `<script src={asset('/app.js')} defer>` in the layout. The CSP runs the
// scripts of the website itself ; a script written in a page gets the nonce of the page.

// The links of the website open in place ; a link to another site opens in a new tab.
for (const link of document.querySelectorAll('a[href^="http"]')) {
    if (new URL(link.href).origin !== location.origin) {
        link.target = '_blank';
        link.rel = 'noopener noreferrer';
    }
}
