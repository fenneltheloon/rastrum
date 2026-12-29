#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Bug reports")

The #cross-link("/integration/desktop-editor.typ", reference: <reporting-a-bug>)[desktop
editor] files bug reports for people without a GitHub account. GitHub only takes
an issue from someone who is signed in, and a key built into the editor could be
taken out of it by anyone. So a small service has the key: the editor sends it
the report, and it files the issue. It is in `services/bug-reports`, a
#link("https://developers.cloudflare.com/workers/")[Cloudflare Worker] of one
file without dependencies.

= What it does
<what-it-does>
- `POST /reports` takes a title, a text and up to six files, 8 MB together. It
  files the issue as a GitHub App, labelled `bug`, and answers with its address.
- `GET /files/…` serves the pictures and exports, which the issue links to.
  GitHub has no way to upload them for a program.

Anyone can call it, and what it writes is public. It therefore takes five
reports a minute and ten a day from one address, and a hundred a day in all; it
checks that a file is a PNG, PDF, SVG or MusicXML, and serves only pictures to
be shown; and it breaks `@names`, so that a report notifies nobody. It keeps a
hash of each address for two days, to count, and the files until you delete them.
A report that is sent twice, since the answer was lost, is filed once.

To delete a file, find its name in the issue and run, in `services/bug-reports`:

```sh
npx wrangler@4 kv key delete --binding FILES --remote "file:NAME.png"
```

= Setting it up
<setting-it-up>
Once, with a free Cloudflare account and Node.js:

+ #link("https://github.com/settings/apps/new")[Make a GitHub App]. Any name
  and home page will do; the name is who the issues are from. Untick
  #emph[Webhook → Active], and under #emph[Repository permissions] set
  #emph[Issues] to #emph[Read and write]. Note its #emph[App ID].
+ On the app's page, #emph[Generate a private key], which downloads a `.pem`
  file, and under #emph[Install App] install it on the `rastrum` repository
  only.
+ In `services/bug-reports`, deploy the service and give it both. The file is
  read as it is; delete it afterwards.
  ```sh
  npx wrangler@4 login
  npx wrangler@4 deploy
  npx wrangler@4 secret put GITHUB_APP_ID
  npx wrangler@4 secret put GITHUB_PRIVATE_KEY < ~/Downloads/NAME.private-key.pem
  ```
+ `deploy` also makes the DNS record and the certificate of
  `bug-reports.rastrum-engraver.org`, whose domain has to be in the same
  Cloudflare account. To run the service somewhere else, change `routes` in
  `wrangler.toml` and the address in `url.txt`, which is built into the editor.
  Editors in use and the pictures in older issues need the old address to keep
  working. While `url.txt` is empty, the editor opens GitHub's form in the
  browser instead.

After a change to the service, `npx wrangler@4 deploy` puts it online.

= Trying it
<trying-it>
`npm test` in `services/bug-reports` tests the service. To try the editor
without filing anything, run the service on your computer with GitHub only
pretended, which prints the issues it would file:

```sh
node services/bug-reports/dev/serve.js
RASTRUM_REPORT_URL=http://127.0.0.1:8787 cargo run -p rastrum-editor
```

`RASTRUM_REPORT_URL` goes before `url.txt`; empty, it turns the service off.
