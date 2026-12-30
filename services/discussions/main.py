"""Copies topics and replies between GitHub Discussions and Discord's forums.

Listens to Discord, and asks GitHub every so often. Both are connections from
here, so nothing has to be reachable from outside. docs/design/discussions.typ
says how to set it up.
"""

import asyncio
import logging
import os
import signal
import sys

import aiohttp
import discord

from bridge import Bridge, SetupError, Store
from on_discord import Discord
from on_github import GitHub, GitHubError

GUILD = "1587723254880014481"

# GitHub category (the end of its address) -> Discord forum channel.
FORUMS = {
    "q-a": "1587726689901879346",  # help
    "show-and-tell": "1587727337817116772",  # show-and-tell
}

POLL = 20  # seconds between questions to GitHub
SWEEP = 30 * 60  # seconds between looks at everything recent, for what was missed

log = logging.getLogger("discussions")


class Client(discord.Client):
    def __init__(self, session):
        intents = discord.Intents(guilds=True, guild_messages=True, message_content=True)
        # Rather an error than a long wait; the next sweep tries again.
        super().__init__(intents=intents, max_ratelimit_timeout=60)
        self.github = GitHub(
            session, os.environ.get("GITHUB_REPOSITORY") or "fenneltheloon/rastrum",
            os.environ["GITHUB_APP_ID"].strip(), os.environ["GITHUB_PRIVATE_KEY"], FORUMS,
        )  # fmt: skip
        self.forums = Discord(self, GUILD, FORUMS)
        self.store = Store(os.environ.get("DATABASE") or "/data/discussions.db")
        self.bridge = Bridge(self.github, self.forums, self.store)
        self.waiting = {}  # topics where something happened, in order
        self.later = {}  # topics to look at when there is nothing else to do
        self.work = asyncio.Event()
        self.jobs = []

    async def setup_hook(self):
        # Signed in to Discord, but not connected yet.
        await self.github.start()
        await self.forums.start()
        self.jobs = [asyncio.create_task(job()) for job in (self.worker, self.poll, self.sweep)]
        log.info("Copying between %s and Discord", self.github.repository)

    def look(self, topics, later=False):
        (self.later if later else self.waiting).update(dict.fromkeys(topics))
        self.work.set()

    async def worker(self):
        """One topic at a time, so that nothing is copied twice."""
        while True:
            await self.work.wait()
            if self.waiting:
                # A new thread is there a moment before its opening post.
                await asyncio.sleep(1)
            queue = self.waiting or self.later
            if not queue:
                self.work.clear()
                continue
            topic = next(iter(queue))
            del queue[topic]
            try:
                await self.bridge.sync(topic)
            except Exception as error:
                log.error("Could not look at %s: %s: %s", topic, type(error).__name__, error)

    async def poll(self):
        seen = {}
        while True:
            try:
                now = await self.github.recent()
                self.look([topic for topic, state in now.items() if seen.get(topic) != state])
                seen = now
            except Exception as error:
                log.error("Could not ask GitHub: %s: %s", type(error).__name__, error)
            await asyncio.sleep(POLL)

    async def sweep(self):
        while True:
            try:
                self.look([*await self.github.recent(), *await self.forums.recent()], later=True)
            except Exception as error:
                log.error("Could not look at everything: %s: %s", type(error).__name__, error)
            await asyncio.sleep(SWEEP)

    def heard(self, channel, parent=None):
        """Something happened in a channel, which may be one of ours."""
        thread = self.get_channel(channel)
        if (parent or getattr(thread, "parent_id", None)) in self.forums.places or self.store.topic(str(channel)):
            self.look([str(channel)])

    async def on_message(self, message):
        if not message.author.bot:
            self.heard(message.channel.id)

    async def on_raw_message_edit(self, event):
        self.heard(event.channel_id)

    async def on_raw_message_delete(self, event):
        self.heard(event.channel_id)

    async def on_raw_bulk_message_delete(self, event):
        self.heard(event.channel_id)

    async def on_raw_thread_update(self, event):
        self.heard(event.thread_id, event.parent_id)


async def main():
    if missing := [n for n in ("DISCORD_BOT_TOKEN", "GITHUB_APP_ID", "GITHUB_PRIVATE_KEY") if not os.environ.get(n)]:
        sys.exit(f"Not set: {', '.join(missing)}")
    agent = {"User-Agent": "rastrum-discussions"}
    async with aiohttp.ClientSession(headers=agent, timeout=aiohttp.ClientTimeout(total=60)) as session:
        async with Client(session) as client:
            stop = lambda: asyncio.create_task(client.close())  # noqa: E731
            for name in (signal.SIGTERM, signal.SIGINT):
                asyncio.get_running_loop().add_signal_handler(name, stop)
            try:
                await client.start(os.environ["DISCORD_BOT_TOKEN"].strip())
            except discord.LoginFailure:
                sys.exit("Discord does not accept DISCORD_BOT_TOKEN.")
            except (SetupError, GitHubError) as error:
                sys.exit(str(error))
            except discord.Forbidden as error:
                sys.exit(f"The bot is not on the server, or misses a permission there: {error}")


if __name__ == "__main__":
    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(levelname)s %(message)s")
    logging.getLogger("discord").setLevel(logging.WARNING)
    asyncio.run(main())
