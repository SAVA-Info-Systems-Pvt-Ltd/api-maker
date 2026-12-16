# __SITE_TITLE__

A shop, rendered by the server at `/ssr/__ACCOUNT_PATH__/__SITE_NAME__/`. It runs at once on the sample products of
`data/products.json` : the list, the filters, the product pages and the cart work. Signing in and placing orders need
the tables and the auth provider below.

## What it shows

| Path | File | What it shows |
|---|---|---|
| `/` | `pages/index.tsx` | Featured products and categories. |
| `/products` | `pages/products/index.tsx` | Filters in the query (`?category=Home&sort=price`), search, pages. Kept a minute for anonymous visitors. |
| `/products/:slug` | `pages/products/[slug].tsx` | A product, and a form which adds it to the cart. |
| `/cart` | `pages/cart.tsx` | The cart : a cookie of slugs and quantities. Prices always come from the products, never from the cookie. |
| `/checkout` | `pages/checkout.tsx` | For signed-in customers (`access`). Saves the order : the rule of `orders` gives it the id of the customer. |
| `/login`, `/register`, `/logout` | `pages/` | Sign in with the auth provider `customers`, sign up (a new customer), sign out. |
| `/account/orders` | `pages/account/` | The orders of the customer : the rule of the table reaches its own, nobody else's. |
| `/api/products` | `pages/api/products.ts` | The products as JSON. |

## Connect the database

1. In a MongoDB instance of the account (named `mongodb` here), make the database `shop` with the tables :
   - `products` : `slug` (unique), `name`, `price`, `category`, `icon`, `description`, `stock`, `featured`, `rating`.
     Load `data/products.json` into it.
   - `customers` : `email` (unique), `password` (a column with hashing), `fullName`, `groups`.
   - `orders` : `customer_id`, `items`, `total`, `status`, `address`, `createdAt`.
2. Make an auth provider (a token generator) named `customers`, on the table `customers`, with `email` as the user
   name and `password` as the password.
3. In `lib/shop.ts`, set `USE_DATABASE` to `true` (and the name of the instance if it is not `mongodb`). Change the
   instance in `site.config.ts` too.

## Who reaches what (`site.config.ts`)

- Every visitor reads `products`, the columns `fields` names only.
- A visitor creates a customer (`allow: ['create']`) and never changes nor removes one ; the new customer gets the
  group `customer`, whatever the page sent (`set`).
- A customer reads and creates its own orders : `where: { customer_id: '$user._id' }` is added to every query, and
  given to every saved order.

Docs : https://docs.apimaker.dev/v4/docs/ssr/index.html
