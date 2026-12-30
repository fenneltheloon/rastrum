#!/usr/bin/env python3
"""Posts new GitHub discussions in the matching Discord forum, and new Discord
forum posts as GitHub discussions, each with a link to the other.

.github/workflows/discussions.yml runs this; see docs/design/discussions.typ.
Only the first post of a topic is copied, not its replies.

Nothing is stored between runs. A topic counts as copied when it links to its
other half, so two topics that somebody linked by hand are left alone too.

Needs DISCORD_BOT_TOKEN, GITHUB_TOKEN and GITHUB_REPOSITORY (owner/name). With
DRY_RUN set, only says what it would do.
"""

import json
import os
import re
import sys
import time
import urllib.error
import urllib.request
from datetime import datetime, timedelta, timezone

GUILD = "1587723254880014481"

# GitHub category (the end of its address) -> Discord forum channel.
FORUMS = {
    "q-a": "1587726689901879346",  # help
    "show-and-tell": "1587727337817116772",  # show-and-tell
}

# Older topics are left alone. Longer than any outage we would sit out.
WINDOW = timedelta(days=7)

DISCORD_EPOCH = 1420070400000
SUPPRESS_EMBEDS = 4


def snowflake_time(snowflake):
    """When a Discord thing was made, which its id says."""
    return datetime.fromtimestamp(((int(snowflake) >> 22) + DISCORD_EPOCH) / 1000, timezone.utc)


def github_time(text):
    return datetime.fromisoformat(text.replace("Z", "+00:00"))


def shorten(text, limit):
    """At most `limit` characters, without leaving a code block open."""
    if len(text) <= limit:
        return text
    text = text[: limit - 6].rstrip() + " …"
    return text + "\n```" if text.count("```") % 2 else text


def quiet(text):
    """Breaks @names, which are other people on GitHub than on Discord. Code
    stays as it is: GitHub notifies nobody from there, and Typst imports have
    an @ that a reader wants to copy."""
    parts = re.split(r"(```.*?```|`[^`\n]+`)", text, flags=re.S)
    parts[::2] = [re.sub(r"@(?=\w)", "@\u200b", part) for part in parts[::2]]
    return "".join(parts)


class Http:
    """JSON over HTTP, which waits once or twice when told to slow down."""

    def __init__(self, base, headers):
        self.base = base
        self.headers = headers

    def __call__(self, method, path, body=None):
        data = None if body is None else json.dumps(body).encode()
        headers = {**self.headers, "Content-Type": "application/json"}
        for attempt in range(3):
            request = urllib.request.Request(self.base + path, data, headers, method=method)
            try:
                with urllib.request.urlopen(request, timeout=30) as response:
                    return json.load(response)
            except urllib.error.HTTPError as error:
                if error.code == 429 and attempt < 2:
                    time.sleep(min(float(error.headers.get("Retry-After") or 5), 60))
                    continue
                detail = error.read().decode(errors="replace")[:300]
                raise RuntimeError(f"{method} {path}: {error.code} {detail}") from None


class Discord:
    def __init__(self, http):
        self.http = http
        self.me = http("GET", "/users/@me")["id"]

    @staticmethod
    def url(thread):
        return f"https://discord.com/channels/{GUILD}/{thread}"

    def threads(self):
        """The forums' open posts. Older ones may be hidden, but not in a week."""
        found = self.http("GET", f"/guilds/{GUILD}/threads/active")["threads"]
        return [t for t in found if t["parent_id"] in FORUMS.values()]

    def messages(self, thread):
        """The first messages of a post, oldest first."""
        found = self.http("GET", f"/channels/{thread}/messages?limit=100&after={int(thread) - 1}")
        return sorted(found, key=lambda m: int(m["id"]))

    def post(self, forum, title, text):
        message = {"content": text, "allowed_mentions": {"parse": []}}
        return self.http("POST", f"/channels/{forum}/threads", {"name": shorten(title, 100), "message": message})["id"]

    def reply(self, thread, text):
        self.http(
            "POST",
            f"/channels/{thread}/messages",
            {"content": text, "allowed_mentions": {"parse": []}, "flags": SUPPRESS_EMBEDS},
        )


class GitHub:
    TOPICS = """query($owner: String!, $name: String!) {
      repository(owner: $owner, name: $name) {
        id
        discussionCategories(first: 25) { nodes { id slug } }
        discussions(first: 50, orderBy: {field: CREATED_AT, direction: DESC}) {
          nodes {
            id number title body url createdAt
            author { login }
            category { slug }
            comments(first: 50) { nodes { body } }
          }
        }
      }
    }"""
    CREATE = """mutation($input: CreateDiscussionInput!) {
      createDiscussion(input: $input) { discussion { id url } }
    }"""
    COMMENT = """mutation($input: AddDiscussionCommentInput!) {
      addDiscussionComment(input: $input) { comment { id } }
    }"""

    def __init__(self, http, repository):
        self.http = http
        self.repository = repository
        owner, name = repository.split("/")
        found = self.query(self.TOPICS, {"owner": owner, "name": name})["repository"]
        self.id = found["id"]
        self.categories = {c["slug"]: c["id"] for c in found["discussionCategories"]["nodes"]}
        self.discussions = found["discussions"]["nodes"]

    def query(self, query, variables):
        answer = self.http("POST", "/graphql", {"query": query, "variables": variables})
        if answer.get("errors"):
            raise RuntimeError("GitHub: " + "; ".join(e["message"] for e in answer["errors"]))
        return answer["data"]

    def create(self, category, title, body):
        about = {"repositoryId": self.id, "categoryId": self.categories[category], "title": title, "body": body}
        return self.query(self.CREATE, {"input": about})["createDiscussion"]["discussion"]["url"]

    def comment(self, discussion, body):
        self.query(self.COMMENT, {"input": {"discussionId": discussion, "body": body}})


def discord_text(discussion):
    body = re.sub(r"<!--.*?-->", "", discussion["body"], flags=re.S)
    body = re.sub(r"<img\b[^>]*>|!\[[^\]]*\]\([^)]*\)", "(picture)", body).strip()
    author = (discussion["author"] or {"login": "someone"})["login"]
    return f"{shorten(body, 1600)}\n\n**{author}** posted this on GitHub: {discussion['url']}".strip()


def github_text(message, thread):
    text = message["content"]
    for user in message.get("mentions", []):
        name = user.get("global_name") or user["username"]
        text = re.sub(rf"<@!?{user['id']}>", lambda _: "@" + name, text)
    text = re.sub(r"<a?(:\w+:)\d+>", r"\1", text)
    text = re.sub(r"<(?:#|@&)\d+>", "(a Discord link)", text)
    author = message["author"].get("global_name") or message["author"]["username"]
    # Discord's addresses of files stop working after a day or so.
    files = len(message.get("attachments", []))
    if files:
        text += f"\n\n*{files} attached file{'s' if files > 1 else ''}: see the post on Discord.*"
    author = re.sub(r"([\\`*_\[\]<>#|~])", r"\\\1", author)
    return quiet(f"{text}\n\n---\n**{author}** posted this [on Discord]({Discord.url(thread)}).".strip())


def sync(discord, github, now, dry_run=False, say=print):
    """Copies what is new, both ways. Returns how many topics failed."""
    failed = 0
    to_discussion = re.compile(
        rf"github\.com/{re.escape(github.repository)}/discussions/(\d+)(?!\d)", re.IGNORECASE
    )
    to_thread = re.compile(rf"discord(?:app)?\.com/channels/{GUILD}/(\d+)")

    # What links to what already.
    threads = []
    thread_of = {}  # discussion number -> thread
    for thread in discord.threads():
        if now - snowflake_time(thread["id"]) > WINDOW:
            continue
        messages = discord.messages(thread["id"])
        starter = next((m for m in messages if m["id"] == thread["id"]), None)
        # The author's own link counts, and the bot's, but not anybody's in a
        # reply: they may only refer to another discussion.
        ours = [m for m in messages if m is starter or m["author"]["id"] == discord.me]
        number = next((int(n) for m in ours for n in to_discussion.findall(m["content"])), None)
        if number is not None:
            thread_of.setdefault(number, thread["id"])
        threads.append((thread, starter, number))
    linked = {}  # discussion number -> whether it links to a thread
    for discussion in github.discussions:
        own = to_thread.findall(discussion["body"])
        said = [t for c in discussion["comments"]["nodes"] for t in to_thread.findall(c["body"])]
        linked[discussion["number"]] = bool(own or said)

    def attempt(what, action):
        nonlocal failed
        say(("Would " if dry_run else "") + what)
        if dry_run:
            return
        try:
            action()
        except (RuntimeError, OSError, KeyError) as error:
            failed += 1
            say(f"  failed: {error}")

    for discussion in reversed(github.discussions):
        forum = FORUMS.get(discussion["category"]["slug"])
        number = discussion["number"]
        if not forum or linked[number] or now - github_time(discussion["createdAt"]) > WINDOW:
            continue

        def copy(discussion=discussion, forum=forum, number=number):
            # Set when a run stopped between the two steps.
            thread = thread_of.get(number) or discord.post(forum, discussion["title"], discord_text(discussion))
            github.comment(discussion["id"], f"This is also [on Discord]({Discord.url(thread)}).")

        attempt(f"link discussion {number} with Discord", copy)

    for thread, starter, number in sorted(threads, key=lambda t: int(t[0]["id"])):
        if number is not None or starter is None or starter["author"].get("bot"):
            continue
        category = next(c for c, forum in FORUMS.items() if forum == thread["parent_id"])

        def copy(thread=thread, starter=starter, category=category):
            known = [d["url"] for d in github.discussions if thread["id"] in to_thread.findall(d["body"])]
            url = known[0] if known else github.create(
                category, shorten(quiet(thread["name"]), 250), github_text(starter, thread["id"])
            )
            discord.reply(thread["id"], f"This is also on GitHub: {url}")

        attempt(f"link Discord post {thread['id']} with GitHub", copy)
    return failed


def main():
    token = os.environ.get("DISCORD_BOT_TOKEN")
    if not token:
        print("DISCORD_BOT_TOKEN is not set, so there is nothing to do. See docs/design/discussions.typ.")
        return 0
    repository = os.environ["GITHUB_REPOSITORY"]
    agent = f"DiscordBot (https://github.com/{repository}, 1)"
    discord = Discord(Http("https://discord.com/api/v10", {"Authorization": f"Bot {token}", "User-Agent": agent}))
    github = GitHub(
        Http("https://api.github.com", {"Authorization": f"Bearer {os.environ['GITHUB_TOKEN']}", "User-Agent": agent}),
        repository,
    )
    failed = sync(discord, github, datetime.now(timezone.utc), bool(os.environ.get("DRY_RUN")))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
