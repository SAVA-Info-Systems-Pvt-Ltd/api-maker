# __SITE_TITLE__

An app for a support team, rendered by the server at `/ssr/__ACCOUNT_PATH__/__SITE_NAME__/` : every page is behind a sign-in
(`defaultAccess: 'authenticated'` in `site.config.ts`), but `/login`, which says `access: 'public'`.

## What it shows

| Path | File | What it shows |
|---|---|---|
| `/login` | `pages/login.tsx` | Sign in with the auth provider `staff`. |
| `/` | `pages/index.tsx` | Numbers of the tickets, a chart of the last 14 days (Chart.js), the latest tickets. |
| `/tickets` | `pages/tickets/index.tsx` | Search as you type with htmx : `/tickets/rows` answers the rows of the table alone. |
| `/tickets/new`, `/tickets/:id` | `pages/tickets/` | A form which creates a ticket, one which changes it ; removing it is for the group `admin`. |
| `/reports` | `pages/reports.tsx` | Charts by priority and by person. |
| `/admin` | `pages/admin/` | For the group `admin` only (`access: { groups: ['admin'] }` in its layout) : others get a 403. |
| `/api/stats` | `pages/api/stats.ts` | The numbers as JSON. |

It runs on the sample tickets of `data/tickets.json`, read only. To keep tickets :

1. Make a table `tickets` (`subject`, `status`, `priority`, `assignee`, `requester`, `body`, `createdAt`,
   `updatedAt`) in the database `helpdesk` of a MongoDB instance (named `mongodb` here). Load `data/tickets.json`.
2. Make an auth provider (a token generator) named `staff` on the table of your team, with a column of groups
   (`admin` for the people who may remove tickets and open /admin).
3. Set `USE_DATABASE` to `true` in `lib/tickets.ts`.

Docs : https://docs.apimaker.dev/v4/docs/ssr/index.html
