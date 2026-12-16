# Security policy

API Maker runs APIs, code and databases for its users, so we take every report seriously. Thank you for helping to
keep it and its users safe.

## Reporting a vulnerability

**Do not open a public issue, a pull request or a discussion for a security problem.**

Report it in private, in one of two ways:

1. On GitHub: open the **Security** tab of this repository and choose **Report a vulnerability**.
2. By e-mail to [contact@apimaker.dev](mailto:contact@apimaker.dev), with `Security` at the start of the subject.

Please write:

- what the problem is, and the version of API Maker and the file, API or page it is in;
- the steps to repeat it, or a small proof of concept;
- what an attacker could do with it;
- how you want to be named if we thank you in public, or that you want to stay unnamed.

We read every report and aim to answer within 5 working days. We tell you when we have a fix, and we agree a date with
you before anything is made public.

## What is in scope

- The engine (`api_maker_be/`): its APIs, the sandboxes that run the code of the accounts, the stores of its own data,
  the encrypted channel of the admin panel, the clients (`api_maker_be/clients/`), and the release scripts and Docker
  image it builds.
- The admin panel (`api_maker_fe/`).
- A secret (token, key, password) that was committed to this repository by mistake. The keys, tokens and passwords of
  the tests are made up on purpose, or are public examples (AWS's documentation keys, Supabase's demo keys).

## What is out of scope

- Reports made only of the output of a scanner, without a proof that the problem is real.
- A setup that the documentation tells you not to use in production: the default passwords of the first sign-in left
  unchanged, an API made public on purpose, the API Maker ports open to the internet without TLS in front.
- Denial of service by volume.
- Social engineering of our staff or users, and physical attacks.
- Problems of a library we use, of a database or of Docker itself. Report those to their makers; tell us too if API
  Maker makes them worse.

## Rules for your tests

- Test on your own installation of API Maker. Do not test a server that is not yours.
- Do not read, change or keep the data of other people.
- Stop when you have shown the problem, and tell us at once if you reached data that is not yours.

## Supported versions

Only the latest release and the current `main` branch get security fixes. A fix goes into `main` first, then into the
next release.
