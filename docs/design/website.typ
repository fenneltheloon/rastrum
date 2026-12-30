#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "The website")

The website has three addresses, and each is a folder of files:

#table(
  columns: 3,
  table.header([Address], [What it is], [Source]),
  [#link("https://rastrum-engraver.org")[`rastrum-engraver.org`]], [the main page, with the downloads], [`website/main`],
  [#link("https://docs.rastrum-engraver.org")[`docs.rastrum-engraver.org`]], [this book], [`docs`],
  [#link("https://sketch.rastrum-engraver.org")[`sketch.rastrum-engraver.org`]], [the playground], [`website/sketch`],
)

The colors, the fonts, the icons and the header that the main page and the playground share
are in `website/shared`. The colors are those of the
#cross-link("/design/logo.typ")[logo].

= What it knows about visitors
<website-privacy>
Nothing. The site sets no cookies, loads nothing from other servers and has no
statistics, and its web server keeps no log of requests. The download button
finds the visitor's system and processor in the browser itself
(`website/main/main.js`), and picks from the links that are already in the page.
Each page is sent with a content security policy that keeps the browser from
asking any other server. The button in the header switches between the system's theme, the light one
and the dark one (`website/shared/theme.js`). Pages open with the system's
theme. A choice lasts for the pages of that address in the same browser tab, is forgotten when the tab is
closed, and is never sent anywhere. The book does the same with its own two buttons: a second
click on one returns to the system's theme (`docs/templates/rastrum.js`).

= Building it
<building-the-website>
```sh
scripts/build-website.sh           # everything, into target/website
scripts/build-website.sh main      # only the main page: needs just Python
python3 -m http.server -d target/website/main
```

`website/build.py` fills in the main page. It asks GitHub for the latest release
and writes a table of the files that release has. The page's button takes the
desktop editor when there is one for the visitor's system, and the `rastrum`
command otherwise. The names of the files are those of
#cross-link("/design/releasing.typ", reference: <names-of-the-files>)[Releasing]: if they change,
change them there too. The link to the Discord server is `DISCORD` in the same file.

The examples on the main page are `website/main/examples/*.ras`, with
more in folders there: `parts` has the cue, `control` those about adjusting the look, and `typst` those about Typst. Their engravings
and their colored code are committed, so that building the page needs neither
Rust nor Node.js. After changing an example, the grammar or the engraver, make them again:

```sh
cargo build --release -p rastrum-cli
scripts/website-examples.sh
```

`scripts/website-fonts.sh` makes the fonts, from `assets/fonts`.

The times in the section on speed are those of
#cross-link("/integration/live-preview.typ", reference: <what-it-costs>)[What it costs]. When you measure them again, change both.

= Publishing it
<publishing-the-website>
The #emph[Website] workflow (`.github/workflows/website.yml`) builds the site for each
change on `main` and after each release. It publishes a container image,
`ghcr.io/fenneltheloon/rastrum-website`, that holds the files and
#link("https://caddyserver.com")[Caddy] to serve them. `website/Caddyfile` is its
configuration. It listens on port 80 and tells the three addresses apart by name.

With another web server in front that does the HTTPS, as a Compose file:

```yaml
services:
  website:
    image: ghcr.io/fenneltheloon/rastrum-website:latest
    pull_policy: always
    restart: unless-stopped
    ports:
      - "8480:80"
```

If that server is a Caddy too, this is all it needs, with the address of the
machine that runs the image:

```text
rastrum-engraver.org, www.rastrum-engraver.org, docs.rastrum-engraver.org, sketch.rastrum-engraver.org {
	reverse_proxy 192.0.2.1:8480
}
```

Without one in front, set `RASTRUM_SCHEME` to `https://` and publish ports 80 and
443: the image then gets its own certificates. Keep its `/data` folder in a volume.

All four names need DNS records that lead to the server. To take a new version, pull
the image again and restart the container.
