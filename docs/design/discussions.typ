#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Discussions and Discord")

A question asked on Discord is hard to find a year later, and one asked on
GitHub is not seen by the people who chat. So a new topic in one place is
posted in the other, by a script without dependencies in `services/discussions`.
A GitHub workflow runs it, so there is no server to look after.

= What it does
<what-it-does>
#table(
  columns: 2,
  table.header([GitHub category], [Discord forum]),
  [Q&A], [`#help`],
  [Show and tell], [`#show-and-tell`],
)

- A new discussion becomes a forum post, usually within a minute.
- A new forum post becomes a discussion. Discord cannot start a workflow, so
  the script looks every ten minutes, and GitHub is sometimes late to run it.
- Each gets a link to the other. Two topics that link to each other already,
  because somebody wrote the links by hand, are left alone.

Only the first post of a topic is copied. The replies stay where they were
written, and so do later edits. A copy names its author but is from a bot, so
its author is not told of replies in the other place. Files attached on Discord
are only mentioned, since Discord's addresses for them stop working. `@names`
are broken, so that a copy notifies nobody.

What people post in those two forums is public on GitHub too. The forums'
guidelines on Discord have to say so.

Nothing is stored between runs: the links are how the script knows what it has
copied. It looks at topics of the last seven days, so an outage of a few days
loses nothing, and turning it on does not copy everything from before.

= Setting it up
<setting-it-up>
Without the bot's token the workflow does nothing. Once, by someone who manages
both the server and the repository:

+ In Discord's #link("https://discord.com/developers/applications")[developer
  portal], make a #emph[New Application]. Its name and picture are who the posts
  are from.
+ Under #emph[Bot], turn on #emph[Message Content Intent]; without it, the
  script gets empty posts. Then press #emph[Reset Token] and copy the token.
+ In the repository's #link("https://github.com/fenneltheloon/rastrum/settings/secrets/actions/new")[Actions
  secrets], save it as `DISCORD_BOT_TOKEN`. Anyone who has it can write as the
  bot, so it belongs nowhere else.
+ Copy the #emph[Application ID] from #emph[General Information], put it in this
  address, and open it to add the bot to the server. The number is the
  permissions: to see channels, read their history, and write posts, replies and
  links.
  ```
  https://discord.com/oauth2/authorize?client_id=APPLICATION_ID&scope=bot&permissions=274877991936
  ```
+ In the Actions tab, run #emph[Discussions and Discord] with
  #emph[Only say what it would do] ticked. It lists the topics it would copy.

GitHub stops scheduled workflows after 60 days without a commit; the Actions tab
has a button to turn it on again.

To link another category, add it to `FORUMS` in `sync.py` with the ID of its
channel, which has to be a forum. In Discord, turn on #emph[Developer Mode]
under #emph[Advanced], and right-click a channel to copy its ID.

= Trying it
<trying-it>
The tests run the script against a pretended Discord and GitHub:

```sh
python3 -m unittest discover services/discussions
```
