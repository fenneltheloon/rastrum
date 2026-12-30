#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Discussions and Discord")

A question asked on Discord is hard to find a year later, and one asked on
GitHub is not seen by the people who chat. So a bot, in `services/discussions`,
keeps the two the same: a topic in one place is also in the other, with all its
replies.

= What it does
<what-it-does>
#table(
  columns: 2,
  table.header([GitHub category], [Discord forum]),
  [Q&A], [`#help`],
  [Show and tell], [`#show-and-tell`],
)

- *Topics.* A new discussion becomes a forum post and a new forum post becomes a
  discussion, each with a link to the other. Topics that were more than a week
  old when the bot first saw them are left alone.
- *Replies* are copied both ways, for as long as the topic exists. On GitHub, a
  reply to a message goes under the comment it belongs to. On Discord it is a
  message that names and links what it replies to.
- *Edits* of a post and of a title change the copy.
- *Deleting* a reply deletes its copy. Deleting only the copy leaves the
  original, and the bot does not copy it again. A deleted topic stays in the
  other place, since others may have replied there.
- *Locked* topics are not written to.

What is written on Discord is on GitHub within a few seconds, and the other way
around within half a minute.

A copy on Discord has the name and the picture of its author on GitHub. On
GitHub it is from the bot, and starts with the author's name on Discord. A long
post is cut off on Discord, with a link to the rest. Files attached on Discord
are only named, since Discord's addresses for them stop working. `@names` are
broken, so that a copy notifies nobody. What other bots write is not copied.

What people write in those two forums is public on GitHub too. The forums'
guidelines on Discord have to say so.

= Setting it up
<setting-it-up>
The bot is a container image, `ghcr.io/fenneltheloon/rastrum-discussions`. It runs
on any machine with Docker. It only makes connections from there, so it needs
neither a domain nor an open port. Once, by someone who manages both the server
and the repository:

+ In Discord's #link("https://discord.com/developers/applications")[developer
  portal], make a #emph[New Application]. Under #emph[Bot], turn on
  #emph[Message Content Intent], then press #emph[Reset Token] and copy the
  token. Anyone who has it can write as the bot.
+ Copy the #emph[Application ID] from #emph[General Information], put it in this
  address, and open it to add the bot to the server. The number is the
  permissions: to see channels and their history, to write messages with links,
  and to manage threads and webhooks.
  ```
  https://discord.com/oauth2/authorize?client_id=APPLICATION_ID&scope=bot&permissions=292594732032
  ```
+ #link("https://github.com/settings/apps/new?name=Rastrum+forum&url=https://github.com/fenneltheloon/rastrum&public=false&webhook_active=false&discussions=write")[Make
  a GitHub App]; the link fills in the form. Its name is who the copies on
  GitHub are from. The one permission it needs is #emph[Discussions: Read and
  write]. Note its #emph[App ID].
+ On the app's page, #emph[Generate a private key], which downloads a `.pem`
  file, and under #emph[Install App] install it on the `rastrum` repository only.
+ Run it as a Compose file, with the three values filled in. Every line of the
  key has to be indented like the first.
  ```yaml
  services:
    discussions:
      image: ghcr.io/fenneltheloon/rastrum-discussions:latest
      pull_policy: always
      restart: unless-stopped
      environment:
        DISCORD_BOT_TOKEN: "..."
        GITHUB_APP_ID: "..."
        GITHUB_PRIVATE_KEY: |
          -----BEGIN RSA PRIVATE KEY-----
          ...
          -----END RSA PRIVATE KEY-----
      volumes:
        - data:/data
  volumes:
    data:
  ```

On TrueNAS, that goes in #emph[Apps → Discover Apps → Install via YAML]. The app's
log says `Copying between fenneltheloon/rastrum and Discord` when all is well, and
otherwise what is missing.

The #emph[Discussions bot] workflow publishes the image after each change on
`main`. The first time, GitHub makes the package private: change that under
#emph[Package settings → Change visibility]. To take a new version, pull the
image again and restart the container.

To link another category, add it to `FORUMS` in `main.py` with the ID of its
channel, which has to be a forum. In Discord, turn on #emph[Developer Mode]
under #emph[Advanced], and right-click a channel to copy its ID.

= How it works
<how-it-works>
There is one operation, `Bridge.sync` in `bridge.py`: read both halves of a topic,
and do what is missing. Discord tells the bot when something happens in a
thread. GitHub it asks every 20 seconds, since GitHub could only tell a public
address. Every half hour, and when it starts, it looks at all recent topics, so
what happened while it was off is copied then.

A small database in `/data` holds what is a copy of what. Each copy also says it
itself, in a comment on GitHub and in the link of the last line on Discord, so
that without the database the bot finds everything again and copies nothing
twice. Only the copies that a moderator deleted would come back.

The tests run it against a pretended Discord and GitHub:

```sh
pip install -r services/discussions/requirements.txt
python3 -m unittest discover services/discussions
```
