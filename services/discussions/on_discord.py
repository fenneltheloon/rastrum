"""The Discord half: posts in forum channels, over discord.py.

Copies are sent through a webhook in the forum, which lets each have the name
and the picture of its author.
"""

import re

import discord

import text
from bridge import Post, SetupError, Topic

SILENT = discord.AllowedMentions.none()
SAID = (discord.MessageType.default, discord.MessageType.reply)


def number(url):
    """The discussion that an address on GitHub is in."""
    found = url and re.search(r"/discussions/(\d+)", url)
    return found and found[1]


def body(message):
    # Mentions as names; it also breaks @everyone.
    said = message.clean_content
    said = re.sub(r"<a?(:\w+:)\d+>", r"\1", said)
    for part in message.message_snapshots:
        said += "\n\n*Forwarded:*\n\n" + "\n".join("> " + line for line in part.content.splitlines())
    said += "".join(f"\n\n*Sticker: {s.name}*" for s in message.stickers)
    if message.poll:
        said += f"\n\n*Poll: {message.poll.question}*"
    # Discord's addresses of files stop working after a day or so.
    if names := ", ".join(f"`{a.filename.replace('`', '')}`" for a in message.attachments):
        said += f"\n\n*Attached, see [the message on Discord]({message.jump_url}):* {names}"
    return said.strip()


class Discord:
    def __init__(self, client, guild, forums):
        self.client, self.guild_id = client, int(guild)
        self.forums = {place: int(id) for place, id in forums.items()}
        self.places = {id: place for place, id in self.forums.items()}
        self.hooks = {}  # forum -> webhook

    async def start(self):
        """Finds or makes the webhooks. Raises when it may not."""
        # Asked here, since signing in without it, again and again, would make
        # Discord revoke the token.
        flags = (await self.client.application_info()).flags
        if not (flags.gateway_message_content or flags.gateway_message_content_limited):
            raise SetupError("Turn on Message Content Intent for the bot, in Discord's developer portal.")
        self.guild = await self.client.fetch_guild(self.guild_id)
        for id in self.places:
            await self._hook(id)

    async def _hook(self, forum):
        if forum not in self.hooks:
            channel = await self.client.fetch_channel(forum)
            found = [w for w in await channel.webhooks() if w.user == self.client.user and w.token]
            self.hooks[forum] = found[0] if found else await channel.create_webhook(name="GitHub Discussions")
        return self.hooks[forum]

    def url(self, thread, message=None):
        return f"https://discord.com/channels/{self.guild_id}/{thread}" + (f"/{message}" if message else "")

    def _post(self, message, thread):
        mine = message.author == self.client.user or message.webhook_id in {w.id for w in self.hooks.values()}
        replies = message.type is discord.MessageType.reply and message.reference
        return Post(
            id=str(message.id), author=message.author.display_name, body=body(message),
            url=self.url(thread, message.id), created=message.created_at, version=str(message.edited_at or ""),
            reply_to=str(message.reference.message_id) if replies else None, mine=mine,
            bot=message.author.bot or bool(message.webhook_id),
            copy_of=text.read_discord(message.content)[0] if mine else None,
        )  # fmt: skip

    async def recent(self):
        """The threads in which something may have happened."""
        found = [t for t in await self.guild.active_threads() if t.parent_id in self.places]
        for id in self.places:
            forum = await self.client.fetch_channel(id)
            found += [t async for t in forum.archived_threads(limit=25)]
        return [str(t.id) for t in found]

    async def _thread(self, id):
        thread = await self.client.fetch_channel(int(id))
        # Nothing in an archived thread can be changed, and a locked one isn't
        # written to at all.
        if thread.archived and not thread.locked:
            thread = await thread.edit(archived=False)
        return thread

    async def topic(self, id):
        try:
            thread = await self.client.fetch_channel(int(id))
        except discord.NotFound:
            return None
        messages = [m async for m in thread.history(limit=None, oldest_first=True)]
        posts = [self._post(m, thread.id) for m in messages if m.type in SAID]
        opened = bool(posts) and posts[0].id == id
        notices = (text.read_discord(m.content)[1] for m in messages if m.author == self.client.user)
        other = (posts[0].copy_of if opened else None) or next(filter(None, notices), None)
        return Topic(
            # Without its opening post there is nothing to make a topic of.
            id=id, title=thread.name, place=self.places.get(thread.parent_id) if opened else None,
            created=thread.created_at or discord.utils.snowflake_time(thread.id), locked=thread.locked,
            posts=posts, other=number(other),
        )  # fmt: skip

    @staticmethod
    def _name(post):
        """Discord refuses names with its own in them."""
        return "GitHub user" if re.search("discord|clyde", post.author, re.I) else post.author

    def _text(self, topic, post, parent, target):
        return text.for_discord(post, (parent.author if not parent.mine else target.author, target.url) if target else None)

    async def create(self, place, title, post):
        hook = await self._hook(self.forums[place])
        made = await hook.send(
            text.for_discord(post), thread_name=text.shorten(title, 100), username=self._name(post),
            avatar_url=post.avatar, allowed_mentions=SILENT, wait=True,
        )  # fmt: skip
        # A thread in a forum has the id of its opening post.
        return str(made.id), str(made.id), self.url(made.id)

    async def notice(self, topic, number, url):
        thread = await self._thread(topic.id)
        await thread.send(text.notice_for_discord(url), allowed_mentions=SILENT)

    async def reply(self, topic, post, parent, target):
        thread = await self._thread(topic.id)
        hook = await self._hook(thread.parent_id)
        try:
            made = await hook.send(
                self._text(topic, post, parent, target), thread=thread, username=self._name(post),
                avatar_url=post.avatar, allowed_mentions=SILENT, wait=True,
            )  # fmt: skip
        except discord.NotFound:
            self.hooks.pop(thread.parent_id, None)  # Somebody deleted the webhook. The next try makes another.
            raise
        return Post(
            id=str(made.id), author=post.author, body="", url=self.url(thread.id, made.id), created=made.created_at,
            mine=True, bot=True, copy_of=post.url,
        )  # fmt: skip

    async def edit(self, topic, id, post, parent, target):
        thread = await self._thread(topic.id)
        hook = await self._hook(thread.parent_id)
        await hook.edit_message(int(id), content=self._text(topic, post, parent, target), thread=thread, allowed_mentions=SILENT)

    async def rename(self, topic, title):
        thread = await self._thread(topic.id)
        await thread.edit(name=text.shorten(title, 100))

    async def delete(self, topic, id):
        thread = await self._thread(topic.id)
        hook = await self._hook(thread.parent_id)
        await hook.delete_message(int(id), thread=thread)

    async def gone(self, topic, id):
        thread = await self.client.fetch_channel(int(topic.id))
        try:
            await thread.fetch_message(int(id))
        except discord.NotFound:
            return True
        return False
