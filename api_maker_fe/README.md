<div align="center">
  <a href="https://apimaker.dev">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="src/assets/brand/logo-dark.svg"/>
      <img width="220" src="src/assets/brand/logo-light.svg" alt="API Maker logo"/>
    </picture>
  </a>

  <h1>API Maker® Admin Panel</h1>

  <p>
    <strong>Build, test, secure and run your backend from the browser.</strong><br/>
    The web app that drives the <a href="../api_maker_be">API Maker engine</a>: instances, APIs, code, tests, security and deployment, in one place.
  </p>

  <p>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-0C53A4?style=flat-square" alt="License: Apache 2.0"/></a>
    <img src="https://img.shields.io/badge/Angular-16-DD0031?style=flat-square&logo=angular&logoColor=white" alt="Angular 16"/>
    <img src="https://img.shields.io/badge/TypeScript-4.9-3178C6?style=flat-square&logo=typescript&logoColor=white" alt="TypeScript 4.9"/>
    <img src="https://img.shields.io/badge/PrimeNG-16-DD0031?style=flat-square" alt="PrimeNG 16"/>
    <img src="https://img.shields.io/badge/Node.js-22-5FA04E?style=flat-square&logo=nodedotjs&logoColor=white" alt="Node.js 22"/>
    <img src="https://img.shields.io/badge/pnpm-10-F69220?style=flat-square&logo=pnpm&logoColor=white" alt="pnpm 10"/>
  </p>

  <p>
    <a href="https://apimaker.dev"><strong>Website</strong></a> ·
    <a href="https://docs.apimaker.dev">Documentation</a> ·
    <a href="https://apimaker.dev/videos">Videos</a> ·
    <a href="../api_maker_be">The engine</a> ·
    <a href="../CONTRIBUTING.md">Contributing</a>
  </p>
</div>

---

This folder is the **admin panel of [API Maker®](https://apimaker.dev)**, the free and open source backend engine. It is
an Angular single-page app. It is the face of the engine in [`../api_maker_be`](../api_maker_be): every screen talks to
that server, and the server serves the built panel itself in every release.

> [!IMPORTANT]
> The panel does not run on its own. Start the engine first: in development it answers its APIs and its WebSockets on
> port **48247**. See [Quick start](#quick-start).

## At a glance

| | |
|---|---|
| **Framework** | Angular 16, TypeScript 4.9, PrimeNG 16 for the widgets, Bootstrap 4 for the modals |
| **Tooling** | Node.js 22 (`.nvmrc`), pnpm 10 (pinned in `packageManager` of `package.json`) |
| **Dev server** | `pnpm start` on **http://localhost:5627** |
| **Talks to** | The engine at `BE_HOST_PORT`: HTTP and WebSockets, inside an [encrypted channel](#the-encrypted-channel) |
| **Ships as** | A static build in `dist/`, which the engine's release puts into every package |
| **Tests** | `node --test`, with no browser needed |

## Contents

- [Quick start](#quick-start)
- [Scripts](#scripts)
- [Project layout](#project-layout)
- [How it works](#how-it-works)
  - [The encrypted channel](#the-encrypted-channel)
  - [What the browser keeps](#what-the-browser-keeps)
  - [The code editors](#the-code-editors)
- [Checks before you push](#checks-before-you-push)
- [Build and release](#build-and-release)
- [Brand and theme](#brand-and-theme)
- [Contributing, security and license](#contributing-security-and-license)

## Quick start

**1. Start the engine.** From [`../api_maker_be`](../api_maker_be): copy `.env.example` to `.env`, fill in its secrets,
then run `scripts/dev/rust.sh`. The engine builds and listens on port `48247`.

**2. Start the panel.**

```sh
nvm use            # Node.js 22, from .nvmrc
pnpm install       # pnpm 10 or newer; it also makes the links of common/ (see below)
pnpm start         # http://localhost:5627
```

`package.json` names the pnpm version the panel is made with (`packageManager`). pnpm and corepack switch to that
version by themselves.

**3. Sign in** with the default administrator:

```text
admin@admin.com | Admin_123456789
```

> [!WARNING]
> These are the default credentials of a new installation. Change the password right after the first sign-in, and never
> expose a server that still uses them.

### Point the panel at another server

`src/environments/environment.ts` names the engine:

```ts
BE_HOST_PORT: 'http://localhost:48247', // the WebSockets too: ws://localhost:48247
```

An engine installed with npm or Docker listens on **48246**: write that port here to use one.

> [!TIP]
> The API Testing page is at `http://localhost:5627/api-info/api-testing/testing`.

### The links of `common/`

`common/assets`, `common/app/enums/shared` and `common/app/interfaces/shared` are links to the same folders in `src/`.
Git does not hold them, so a fresh clone builds on every system. `scripts/links.js` makes them at `pnpm install`, and
`pnpm start`, the builds and `npm test` make them again when they are missing.

## Scripts

| Command | What it does |
|---|---|
| `pnpm start` | Development server on port **5627**, with hot module replacement. |
| `pnpm run build:prod-fe` | The production build, minified, in `dist/`. |
| `pnpm run build:prod-fe:stats` | The production build, plus `stats.json` to study the bundle size. |
| `npm test` | Every test in `tests/`, with the test runner of Node.js. |

## Project layout

```text
api_maker_fe/
├── src/
│   ├── app/
│   │   ├── enums/shared/        Enums, read by common/ too
│   │   ├── interfaces/shared/   Interfaces, read by common/ too
│   │   ├── modules/             One folder per section of the panel
│   │   ├── services/models/     Services that call the engine; most extend BaseServiceS
│   │   └── shared/              Components used across screens
│   ├── assets/                  Brand, styles, fonts and the code editor page
│   └── environments/            Where the engine is (BE_HOST_PORT)
├── common/app/                  Services, components and interceptors shared by the whole app
├── scripts/links.js             Makes the links of common/
└── tests/                       Tests run with node --test
```

**Conventions**

| Kind | File names |
|---|---|
| Component | `name.c.ts`, `name.c.html`, `name.c.scss` |
| Module | `name.m.ts` |
| Service | `name.s.ts` |
| Style | 4-space indentation; PrimeNG widgets; Bootstrap 4 modals |

## How it works

### The encrypted channel

Every request from the panel to the engine travels inside an encrypted channel (`am-sc1`), on top of HTTP. That covers
the admin APIs, the requests the API Testing page sends to try an API, and the WebSocket of each tab. The panel is
shipped with **no secret**: nothing it is built with can open the channel.

```mermaid
sequenceDiagram
    autonumber
    participant P as Admin panel
    participant E as API Maker engine
    P->>E: POST /api/secure/handshake (ECDH P-256 public key)
    E-->>P: Its public key and a ticket, valid for 12 hours
    Note over P,E: Both sides derive the session key with HKDF-SHA256
    P->>E: POST /api/secure/request (sealed with AES-256-GCM)
    E-->>P: Sealed answer, opened by the panel
    Note over P,E: When the engine says the session is over, the panel opens a new one
```

| File | Role |
|---|---|
| `common/app/services/secure-channel-c.s.ts` | The session: handshake, sealing, opening, renewal. `axios()` for the API Testing page and `webSocket()` for the WebSocket (its query and every message sealed). |
| `common/app/interceptor/secure-channel.interceptor.ts` | The last HTTP interceptor. Every `HttpClient` request for `BE_HOST_PORT` goes through the channel, with the headers the other interceptors added. |
| `window.__amSecureFetch` (`SecureChannelCS.fetch`) | The same channel for the iframes of the panel, which are not Angular code: the code editors load their types with it, and the table viewer of API Testing saves and removes rows with it. |
| `common/app/services/secure-crypto.ts` | Web Crypto, and its own implementation of the same algorithms where a page has none (plain HTTP from a host other than `localhost`). |

Passwords, secrets, settings, and the tokens and code of API Testing travel as they are, inside the channel.

### What the browser keeps

The panel encrypts two things in the browser's local storage: the signed-in user with its tokens, and the remembered
`x-custom-authorization`. The passphrase is random (`GeneralCS.localSecret`) and is kept in the same storage, which the
panel empties at sign-out.

### The code editors

Every code editor is an iframe of `src/assets/public/monaco-editor/index.html`, with its own Monaco and its own
TypeScript (`common/app/components/monaco-editor`). What its TypeScript is given depends on what the editor holds:

| The editor holds | Its TypeScript is given | Who asks for the types |
|---|---|---|
| **Code that runs in a sandbox**: a custom API, a hook, a utility class… | `types`, the declarations of Node.js and of the account's packages, its utility classes and its tables | The form (`MonacoCS.loadSchemaEditorSettings`) |
| **Settings** (`typesFor="settings"`): a Basic Info tab, the settings of APIs, a schema, a secret | What settings can use (`POST …/settings-types`), in place of the packages. The engine runs settings itself when they are saved, in no sandbox, so they have no npm packages and only a few Node.js names. The editor marks what is not there, and next to a missing module it says what settings have. | The editor itself |

`tests/editor/editor-types.test.js` also reads the templates: the nine forms whose editor holds settings name
`typesFor="settings"`, and no other template does.

## Checks before you push

**1. Type-check the code and the templates**

```sh
node_modules/.bin/ngc -p tsconfig.app.json --noEmit
```

`ngc` finds a wrong property name or an `@Input` that does not exist. `tsc` alone reads no `.html` file.

> [!NOTE]
> `ngc` does not check what is inside an `*ngIf` or an `*ngFor`. Look at those screens in the browser.

**2. Run the tests**

```sh
npm test
```

It runs `tests/**/*.test.js` with the test runner of Node.js (`node --test`).

<details>
<summary><strong>How the editor tests work</strong></summary>

<br/>

`tests/editor/editor-types.test.js` checks what the TypeScript of an editor is given, by what the editor holds. It runs
the editor page itself (`index.js`) with a window, a Monaco and a server that are just enough for it. It then hands the
files the page gave its TypeScript to the TypeScript of this project (the `typescript` package), and asks what an editor
asks: what is offered, and what is marked as an error.

Three files are copies of what the engine answers. Refresh them when the engine changes:

| File | Copy of |
|---|---|
| `tests/editor/language-types.json` | The tables of a small shop, as the engine answers `…/language-types` |
| `tests/editor/settings-types.json` | What the engine gives the editors of settings |
| `tests/editor/settings-defaults.json` | The code a new item of each kind of settings starts with |

</details>

## Build and release

The panel is a static build:

```sh
pnpm run build:prod-fe      # dist/
```

`____BE_HOST_PORT____` and `____VERSION____` in `src/environments/environment.prod.ts` are placeholders. The engine
replaces them in the built `main.js` when it serves the file, so one build works on every server. The WebSockets use the
address of `BE_HOST_PORT`, with `ws://` or `wss://`.

A release never ships this folder on its own. The release script of the engine takes the built panel
(`--panel=<folder>`, the folder that holds `index.html`) and puts it into every package and archive of the engine. The
engine then serves it, on port **4626** of an installation.

## Brand and theme

The brand lives in two places:

- **Logos**: `src/assets/brand/`
- **Colours**: `src/assets/styles/root-styles.css`

## Contributing, security and license

- **Contributing**: read [CONTRIBUTING.md](../CONTRIBUTING.md) before you open a pull request.
- **Security**: report a vulnerability in private, as [SECURITY.md](../SECURITY.md) says. Do not open a public issue.
- **Code of Conduct**: everyone who takes part follows the [Code of Conduct](../CODE_OF_CONDUCT.md).
- **Help**: the [documentation](https://docs.apimaker.dev) and the [videos](https://apimaker.dev/videos).

Licensed under the [Apache License, Version 2.0](LICENSE). See [NOTICE](NOTICE).

<sub>API Maker® is a trademark of SAVA Info Systems Private Limited. The license does not grant permission to use the
name or the logo.</sub>

<p align="right"><a href="#readme">Back to top</a></p>
