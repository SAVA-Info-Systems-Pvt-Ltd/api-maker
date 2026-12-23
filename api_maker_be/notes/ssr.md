# SSR websites

Websites an account writes in TSX, rendered by this server at `/ssr/<apiPath>/<website>/<path>` : the path of the
account (`apiPath`, as the addresses of its APIs have it), then the name of the website, unique in the account (the
unique index `{ user, name }` of `am_ssr_websites`). A reverse proxy in front of the server shows a website at the root
of a domain of its own. This note says how the pieces fit ; the docs (https://docs.apimaker.dev, `v4/docs/ssr/`) say
how to use them.

## The pieces

| Piece | Where | What it does |
|---|---|---|
| **Compiler** | `crates/am-tsc/src/ssr`, in the program `am_tools` | TSX to JavaScript (CommonJS), when a file is saved. JSX is compiled to string templates : an element with static parts is one array of texts, written once ; no virtual DOM, nothing walked at render time. Also reads what a page says of itself without running it (`export const config = {...}`, its exports, its imports). |
| **Router** | `crates/am-ssr/src/routes.rs` | The files of `pages/` as routes : `index.tsx`, `about.tsx`, `[id].tsx`, `[...rest].tsx`, `[[...rest]].tsx`, `(group)/`, `_layout.tsx`, `_middleware.ts`, `_404.tsx`, `_error.tsx`, endpoints (`.ts`). The files of `public/` as they are. |
| **Engine** | `crates/am-ssr/src/{engine,pool}.rs` | QuickJS, on threads of its own (`ssr.workers`). A thread keeps one engine per website it renders : the JavaScript of the website is compiled into it once. A render is a task of that thread ; what the page asks of the server (`ctx.db`, `ctx.auth`, ...) is a promise which the server resolves. |
| **Runtime** | `crates/am-ssr/assets/runtime.js` | The JavaScript of the engine : modules (`require`), the helpers of compiled JSX, the steps of a render (middlewares, action, loader, page, layouts, head), `ctx`. |
| **Server side** | `crates/am-core/src/ssr` | The websites and their files in MongoDB, the admin routes, the session of a visitor and its tokens, who may open a page, what a page may read and write, the cache of pages, git. |
| **HTTP** | `crates/am-server/src/routes.rs` | `/ssr/<apiPath>/<website>/...` (`am_core::ssr::route`) : the body of a form, the answer with its cookies, compression. |
| **Panel** | The admin panel, `/ssr-websites` | The websites, the tree of their files (`ssr-files`), the editor, the preview (beside the editor or under it, at the size of a device), the libraries, the history of a file, images made smaller (`ssr-compress`). |
| **Images** | `crates/am-images`, `crates/am-core/src/ssr/images.rs` | Images made smaller : MozJPEG, libwebp, PNG without loss, a largest size. |

## Security, the defaults

- **Text is escaped.** Every value written into a page is escaped where it is written (text, attribute) ; HTML which
  is not escaped is asked for by name (`raw()`, `dangerouslySetInnerHTML`). `javascript:` addresses are refused.
- **A page reads what its website allows.** `ctx.db` reaches only the tables `site.config.ts` lists (`data.read`,
  `data.write`), with the conditions it gives each (row rules : `{ customer_id: '$user._id' }`), which are added to
  every call. Nothing is listed by default : a new website reads nothing.
- **`ctx.api` calls APIs as the visitor** : the access of the API, the groups of the API user of the website, the
  tokens of the visitor its providers ask for, and its hooks, as for a request of the visitor's browser.
- **`ctx.sys` is `g.sys`** (everything the account may do) : off unless `data.allowSys` turns it on.
- **Writes are kept to what a rule allows** : a rule of `data.write` may say `allow: ['create']` (or `update`,
  `delete`) ; another write of that table is refused (`403`). `allow` in a rule of `data.read` is a problem.
- **Who may open a page** is said by the page and its layouts (`access`), read when the file is saved : the server
  refuses a visitor before any code of the page runs.
- **Closed when unsure** : a `config` of a page or a layout which can not be read, or a `defaultAccess` which is no
  access, gives `Access::Nobody` (`403` for everyone) and a problem of the website ; never a page open to all.
- **Sessions** : the tokens of a visitor are kept in a cookie sealed with AES-256-GCM (a key of the installation and
  the website), `HttpOnly`, `SameSite=Lax`, `Secure` over TLS, one per website.
- **Forms** : every `<form method="post">` gets a CSRF token, and an unsafe method without a valid one is refused.
- **CSP** with a nonce for every `<script>` the page writes ; the origins of the UI libraries are allowed.
- **Cache** : a page is kept for everyone only when it says so and the visitor is anonymous ; per visitor otherwise.
  A render which read what belongs to its visitor (cookies, headers, ip, locale, CSRF token : `personal` in its
  meta, set by `runtime.js`) is never kept for everyone (`x-am-cache: BYPASS`), nor a request which carries
  one-time messages (flash), nor a page whose code signed a visitor in or out. A page per visitor is kept for the
  provider, the groups and the claims of the visitor (`visitor.rs`, `whom`) : an id alone is not enough, two providers can
  give the same one. A browser keeps it for the same cookies only (`vary: cookie`).
- **Tags** : `ctx.revalidate` drops the pages of a tag on every server (the event `pages_dropped`). A page which is
  being made at that moment is sent and not kept (`cache.rs`, `Render::is_dropped`). `ctx.cache` does the same with
  its keys in Redis (`kv.rs`, `keep_made`). Kept pages do not follow the tables they show.
- **Errors** : a visitor reads the message of an error thrown on purpose, a sentence otherwise. The preview of the
  panel shows the stack, and why a file does not compile (`500 : pages/x.tsx does not compile : ...`).
- **The preview** is opened by a pass sealed with `passJWT` for one website, 12 hours. Live reload (`/_am/live`)
  answers the preview only.
- Each website has its own engine, memory limit and time limit ; nothing of one website is seen by another.
- **The panel and the websites are different origins** : the panel has a port of its own (`adminPanel.port`).

## Markers

What depends on the request and not on the page is written as a marker by the compiled page and replaced by the
server when the answer leaves : `\0B` the base path (`/ssr/acme/shop`, or nothing behind a domain), `\0C` the CSRF
token, `\0N` the nonce of the CSP. Escaped text never holds `\0` : what a visitor wrote can not become a marker.

The server (`serve.rs`) writes `window.__AM_SSR__ = {"base": "\0B", "site": "<name>", "csrf": "\0C"}` into the
head, so the scripts of a page know the base path and the token : the markers are written raw there, never
JSON-escaped.

## Admin routes

`POST /api/sites/ssr/:apiPath/<name>` (`crates/am-core/src/ssr/routes.rs`), for the people of the panel : `list`,
`get` (files, routes with their access, problems, libraries, settings), `create` (from a template), `update`,
`remove`, `duplicate`, `file`, `sources` (the code of a website for the types of the editor), `save-file`,
`remove-file`, `move-file`, `copy-file` (a file, or a folder with what is below it ; a folder never goes inside itself,
`site.config.ts` stays where it is), `templates`, `preview` (the address with its pass), `libraries` (the catalog),
`add-library`, `types` (`am-ssr.d.ts`), `stats`, `file-history` and `revert-file` (git, below), `images` and
`compress-images` (images, below). The addresses they answer (`url` of a website, `preview`) carry the `apiPath` of
the route.

The panel keeps no empty folder on the server : a folder made in its tree lives in the browser until a file goes into
it, as git keeps none.

## Templates

`crates/am-ssr/templates/` : `catalog.json` lists the websites (Starter, Blank, Blog, Shop, Dashboard, Landing,
Docs : their features, libraries, what they need, the paths to try) and the models of a new file (`_pages/`).
`build.rs` puts every file into the binary ; `__SITE_NAME__`, `__SITE_TITLE__`, `__ACCOUNT_PATH__` and `__NAME__` are
filled when a website or a file is made (`src/templates.rs`). `tests/templates.rs` renders every route of every template, checks
the paths to try, and runs `tsc` on each when `AM_SSR_TSC` names it.

## UI libraries

`libraries.json` of a website, not the packages of the sandbox : the catalog (`crates/am-ssr/src/libraries.rs`,
with SRI hashes) or any npm package from a CDN. A library loads on every page or on the pages it names, and its
origin is added to the CSP. `"selfHost": true` copies its files into `public/_lib/<package>@<version>/`, with the
files its CSS links to (fonts), checked against their hashes (`crates/am-core/src/ssr/libraries.rs`).

## Images

`crates/am-images` makes an image smaller : read with `image` (JPEG with zune-jpeg, PNG, WebP, GIF, BMP, all in Rust),
turned as its EXIF says, made to fit a box with Lanczos 3 (the colours multiplied by their alpha first : no dark
fringe), written as JPEG with MozJPEG (`mozjpeg`, its C built in ; SIMD with `nasm` on x86, GAS on ARM, none without),
as WebP with libwebp (`webp`) or as PNG with the `png` crate, in the smallest form which loses nothing (a palette of
1/2/4/8 bits, greys, no alpha nobody sees) or with a palette of 256 colours made by NeuQuant (`color_quant`) and
Floyd–Steinberg when asked. EXIF, XMP and IPTC are not written again ; the ICC profile of a JPEG is, unless asked.
An animation is refused (`Error::Animated`) rather than flattened ; a header past 16 383 pixels a side is refused
before a pixel is made. Its tests draw their images.

`crates/am-core/src/ssr/images.rs` : `images` lists the images below a folder with what their headers say ;
`compress-images` makes up to 50 of them (the panel sends 2 a request, 2 requests at a time, and shows each result as
it comes) as a trial (`dryRun` : nothing written ; `preview` : the bytes of one) or for good. Half of the processors
(1 to 8) make images at once in the process, each on a blocking thread. What a trial made is kept 15 minutes (128 MiB
at most, by the hash of the file and the options) : the run which follows writes it without making it again. A result
which is not smaller is not written (`onlySmaller`). An image written as another format gets its extension, its
original goes (`replaceOriginal`), and the texts of the website which name it name the new file (`updateReferences` :
its address `/img/a.png`, its path in the website, its path from a text of `public/`, each where it stands alone).
The writes of a website are one at a time (two requests changing the same text would lose a change).
`saveAs` writes the result of one image as a new file instead (`new_path_as` : the extension of its format) : the
original and the texts stay as they are, `onlySmaller` says nothing of it, and a path which is taken is refused
(`skipped`).

## Git

A website is `src/ssr/<name>/` in the repository of the account (`SyncType::SsrWebsites`,
`crates/am-core/src/ssr/git.rs`) : `website.yaml` (name, title, description, template, whether it answers) and its files as
they are. `tsconfig.json` (when the website has none) and `am-ssr.d.ts` are written for editors, `GENERATED` in the
status, and never read back. A pull applies the files which changed and removes the ones gone ; a website missing
from the branch is removed, as the items of every other kind. The Git page takes a change of a file back from the
commit.

The history of a file, a folder or the whole website (`crates/am-core/src/ssr/history.rs`, routes `file-history` and
`revert-file`) answers what the history of an item answers (`IGitFileHistory`) : the panel shows it in the dialog of
every history (`GitItemHistoryC`, given `loadHistory` and `revertToVersion`). The commits are found as the history of
an item finds them (`git::history::commits_of_folder`, from a clone without checkout), the files keyed by their paths
in the website ; a file which is no text reads as its format, its pixels, its size and its hash. A revert writes a
file as the commit has it, makes a folder what the commit has (removing what it has not, never `site.config.ts`), or
applies the whole website with its `website.yaml` as a pull does.

The local client has the same folders, both ways : the folder of a website it sends is saved as a pull saves it, but
a file with a part starting with `.` stays (the local client never reads nor sends those) ; a folder it deleted takes
its website away (`crates/am-core/src/git/local.rs`). A developer reads into the websites of its administrator. What
the panel saves is sent to it behind the answer (`ssr::git::tell_local_client`) : the website alone after a save, a
full sync after a removal, a move or a rename.
