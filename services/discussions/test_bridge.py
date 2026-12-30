"""Runs the bot against a pretended Discord and GitHub, on the level of HTTP.

pip install -r services/discussions/requirements.txt
python3 -m unittest discover services/discussions
"""

import json
import logging
import re
import unittest
from datetime import datetime, timedelta, timezone

import aiohttp
import discord
from aiohttp import web
from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric import rsa

import on_github
import text
from bridge import Bridge, SetupError, Store
from on_discord import Discord
from on_github import GitHub

NOW = datetime(2027, 1, 10, tzinfo=timezone.utc)
GUILD, HELP, BOT, HOOK = "100000000000000001", "100000000000000002", "100000000000000003", "100000000000000004"
KEY = rsa.generate_private_key(65537, 2048).private_bytes(
    serialization.Encoding.PEM, serialization.PrivateFormat.TraditionalOpenSSL, serialization.NoEncryption()
)
ANN = {"id": "5", "username": "ann", "global_name": "Ann", "discriminator": "0", "avatar": None}
ME = {"id": BOT, "username": "Rastrum", "global_name": None, "discriminator": "0", "avatar": None, "bot": True}


def answer(data, status=200):
    # discord.py wants exactly this type, without a charset.
    return web.Response(body=json.dumps(data).encode(), status=status, headers={"Content-Type": "application/json"})


class World:
    """Both services. What is in `writes` was done by the bot."""

    def __init__(self):
        self.clock = NOW - timedelta(hours=1)
        self.threads, self.discussions, self.writes, self.hook, self.intent = {}, {}, [], False, True
        self.refuse = None

    def tick(self):
        self.clock += timedelta(seconds=1)
        return self.clock.isoformat()

    # Discord

    def message(self, thread, content, author=ANN, reply_to=None, **more):
        time = self.tick()
        id = str(discord.utils.time_snowflake(self.clock))
        message = {
            "id": id, "channel_id": thread or id, "author": author, "content": content, "timestamp": time,
            "edited_timestamp": None, "tts": False, "mention_everyone": False, "mentions": [], "mention_roles": [],
            "attachments": [], "embeds": [], "pinned": False, "type": 19 if reply_to else 0, **more,
        }  # fmt: skip
        if reply_to:
            message["message_reference"] = {"message_id": reply_to, "channel_id": thread, "guild_id": GUILD}
        if thread:
            self.threads[thread]["messages"].append(message)
        return message

    def thread(self, name, content, **more):
        first = self.message(None, content, **more)
        self.threads[first["id"]] = {"name": name, "messages": [first], "archived": False, "locked": False}
        return first["id"]

    def said(self, thread):
        return [m["content"] for m in self.threads[thread]["messages"]]

    def channel(self, id):
        thread = self.threads[id]
        meta = {"archived": thread["archived"], "locked": thread["locked"], "auto_archive_duration": 1440,
                "archive_timestamp": self.clock.isoformat()}  # fmt: skip
        return {"id": id, "type": 11, "guild_id": GUILD, "parent_id": HELP, "owner_id": "5", "name": thread["name"],
                "message_count": 1, "member_count": 1, "rate_limit_per_user": 0, "thread_metadata": meta}  # fmt: skip

    async def discord(self, request):
        method, path = request.method, request.path.removeprefix("/discord")
        body = await request.json() if request.can_read_body else None
        hook = {"id": HOOK, "token": "t", "type": 1, "channel_id": HELP, "guild_id": GUILD, "name": "x", "avatar": None, "user": ME}
        gone = answer({"code": 10003, "message": "Unknown"}, status=404)
        if path == "/users/@me":
            return answer(ME)
        if path == "/oauth2/applications/@me":
            app = {"id": BOT, "name": "Rastrum", "description": "", "icon": None, "bot_public": False, "summary": "",
                   "bot_require_code_grant": False, "verify_key": "", "owner": ANN, "flags": self.intent << 19}  # fmt: skip
            return answer(app)
        if path == f"/guilds/{GUILD}":
            return answer({"id": GUILD, "name": "Rastrum", "roles": [], "emojis": [], "features": []})
        if path == f"/guilds/{GUILD}/threads/active":
            return answer({"threads": [self.channel(t) for t in self.threads], "members": []})
        if path == f"/channels/{HELP}/threads/archived/public":
            return answer({"threads": [], "members": [], "has_more": False})
        if path == f"/channels/{HELP}":
            return answer({"id": HELP, "type": 15, "guild_id": GUILD, "name": "help", "position": 1,
                                      "permission_overwrites": [], "available_tags": [], "nsfw": False})  # fmt: skip
        if path == f"/channels/{HELP}/webhooks":
            if method == "POST":
                self.hook = True
                return answer(hook)
            return answer([hook] if self.hook else [])
        if method != "GET":
            self.writes.append((method, path, body))
        if found := re.fullmatch(rf"/webhooks/{HOOK}/t(?:/messages/(\d+))?", path):
            thread = request.query.get("thread_id")
            if self.refuse and self.refuse in (body or {}).get("content", ""):
                return answer({"code": 1, "message": "no"}, status=400)
            if body:
                assert len(body["content"]) <= 2000 and body["allowed_mentions"] == {"parse": []}, body
            assert not thread or not self.threads[thread]["archived"]
            if method == "DELETE":
                messages = self.threads[thread]["messages"]
                messages.remove(next(m for m in messages if m["id"] == found[1]))
                return web.Response(status=204)
            if method == "PATCH":
                message = next(m for m in self.threads[thread]["messages"] if m["id"] == found[1])
                message.update(content=body["content"], edited_timestamp=self.tick())
                return answer(message)
            author = {"id": HOOK, "username": body["username"], "discriminator": "0000", "avatar": None, "bot": True}
            if name := body.get("thread_name"):
                id = self.thread(name, body["content"], author=author, webhook_id=HOOK)
                return answer(self.threads[id]["messages"][0])
            return answer(self.message(thread, body["content"], author, webhook_id=HOOK))
        found = re.fullmatch(r"/channels/(\d+)(/messages)?(?:/(\d+))?", path)
        if not found or found[1] not in self.threads:
            return gone
        thread = self.threads[found[1]]
        if found[3]:
            message = next((m for m in thread["messages"] if m["id"] == found[3]), None)
            return answer(message) if message else gone
        if found[2] and method == "POST":
            return answer(self.message(found[1], body["content"], ME))
        if found[2]:
            after = int(request.query.get("after", 0))
            return answer([m for m in reversed(thread["messages"]) if int(m["id"]) > after][-100:])
        if method == "PATCH":
            thread.update(body)
        return answer(self.channel(found[1]))

    # GitHub

    def node(self, id, body, login="bea", kind="User", **more):
        author = {"__typename": kind, "login": login, "avatarUrl": "https://a.example/b.png"}
        return {"id": id, "url": f"https://github.com/o/r/discussions/{id}", "body": body, "createdAt": self.tick(),
                "lastEditedAt": None, "deletedAt": None, "author": author, **more}  # fmt: skip

    def discussion(self, title, body, category="q-a", **more):
        number = 300 + len(self.discussions)
        node = self.node(str(number), body, **more)
        node |= {"id": f"D_{number}", "number": number, "title": title, "locked": False, "category": {"slug": category}, "all": []}
        self.discussions[number] = node
        return number

    def comment(self, number, body, reply_to=None, **more):
        comments = self.discussions[number]["all"]
        id = f"DC_{number}_{len(comments)}"
        node = self.node(id, body, **more) | {"to": reply_to}
        node["url"] = f"https://github.com/o/r/discussions/{number}#discussioncomment-{len(comments)}"
        comments.append(node)
        return id

    def find(self, id):
        return next(n for d in self.discussions.values() for n in [d, *d["all"]] if n["id"] == id)

    def bodies(self, number):
        return [c["body"] for c in self.discussions[number]["all"] if not c["deletedAt"]]

    @staticmethod
    def page(nodes, size, after):
        start = int(after or 0)
        info = {"hasNextPage": start + size < len(nodes), "endCursor": str(start + size)}
        return {"pageInfo": info, "nodes": nodes[start : start + size]}

    async def github(self, request):
        path = request.path.removeprefix("/github")
        if path == "/app":
            return answer({"slug": "rastrum-bot"})
        if path.endswith("/installation"):
            return answer({"id": 1})
        if path.endswith("/access_tokens"):
            return answer({"token": "t"})
        asked = await request.json()
        query, given = asked["query"], asked["variables"]
        return answer({"data": self.graphql(query, given)})

    def graphql(self, query, given):
        me = {"login": "rastrum-bot", "kind": "Bot"}
        put = given.get("input")
        if put:
            self.writes.append(("GitHub", re.search(r"\{ ?\n?\s*(\w+)", query[query.index(")") :])[1], put))
        if query == on_github.REPOSITORY:
            return {"repository": {"id": "R", "discussionCategories": {"nodes": [{"id": "C", "slug": "q-a"}]}}}
        if query == on_github.TOPIC:
            node = self.discussions.get(given["number"])
            if not node:
                return {"repository": {"discussion": None}}
            top = [c for c in node["all"] if not c["to"]]
            page = self.page(top, 50, given["after"])
            page["nodes"] = [c | {"replies": self.page(self.replies(c), 50, None)} for c in page["nodes"]]
            return {"repository": {"discussion": node | {"comments": page}}}
        if query == on_github.MORE_REPLIES:
            return {"node": {"replies": self.page(self.replies(self.find(given["id"])), 100, given["after"])}}
        if query == on_github.GONE:
            return {"node": self.find(given["id"])}
        if query == on_github.CREATE:
            node = self.discussions[self.discussion(put["title"], put["body"], **me)]
            return {"createDiscussion": {"discussion": node}}
        if query == on_github.ADD:
            assert not put.get("replyToId") or not self.find(put["replyToId"])["to"]
            id = self.comment(int(put["discussionId"][2:]), put["body"], put.get("replyToId"), **me)
            return {"addDiscussionComment": {"comment": self.find(id)}}
        if query in (on_github.UPDATE, on_github.EDIT):
            node = self.find(put.get("commentId") or put["discussionId"])
            node.update({k: put[k] for k in ("title", "body") if k in put}, lastEditedAt=self.tick())
        elif query == on_github.DELETE:
            self.find(put["id"])["deletedAt"] = self.tick()
        else:
            raise AssertionError(query)

    def replies(self, comment):
        return [c for c in self.discussions[int(comment["id"].split("_")[1])]["all"] if c["to"] == comment["id"]]


class BridgeTest(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        logging.disable(logging.CRITICAL)
        self.world = World()
        app = web.Application()
        app.router.add_route("*", "/discord/{path:.*}", self.world.discord)
        app.router.add_route("*", "/github/{path:.*}", self.world.github)
        self.runner = web.AppRunner(app)
        await self.runner.setup()
        site = web.TCPSite(self.runner, "127.0.0.1", 0)
        await site.start()
        base = f"http://127.0.0.1:{self.runner.addresses[0][1]}"
        self.real, discord.http.Route.BASE = discord.http.Route.BASE, base + "/discord"
        self.session = aiohttp.ClientSession()
        self.client = discord.Client(intents=discord.Intents.none())
        await self.client.login("token")
        self.github = GitHub(self.session, "o/r", "1", KEY, {"q-a": HELP}, base + "/github")
        self.github.pause = 0
        self.discord = Discord(self.client, GUILD, {"q-a": HELP})
        await self.github.start()
        await self.discord.start()
        self.restart()

    async def asyncTearDown(self):
        discord.http.Route.BASE = self.real
        await self.client.close()
        await self.session.close()
        await self.runner.cleanup()
        logging.disable(logging.NOTSET)

    def restart(self):
        """Without the database."""
        store = Store(":memory:")
        self.addCleanup(store.db.close)
        self.bridge = Bridge(self.github, self.discord, store, lambda: NOW)

    async def sync(self, id):
        """Syncs, and checks that a second time finds nothing to do."""
        await self.bridge.sync(str(id))
        made = len(self.world.writes)
        await self.bridge.sync(str(id))
        self.assertEqual(self.world.writes[made:], [])

    async def linked(self):
        thread = self.world.thread("Slurs", "How do I slur?")
        await self.sync(thread)
        return thread, 300

    async def test_from_discord(self):
        thread, number = await self.linked()
        made = self.world.discussions[number]
        self.assertEqual(made["title"], "Slurs")
        url = f"https://discord.com/channels/{GUILD}/{thread}/{thread}"
        self.assertEqual(made["body"], f"<!-- discord:{thread} -->\n**Ann** [on Discord]({url}):\n\nHow do I slur?")
        self.assertEqual(self.world.said(thread)[1], "This is also [on GitHub](<https://github.com/o/r/discussions/300>).")

    async def test_from_github(self):
        number = self.world.discussion("Ties", "And ties? @ann <!-- hidden -->\n![x](https://e.example/p.png)")
        await self.sync(number)
        (thread, made), = self.world.threads.items()
        self.assertEqual(made["name"], "Ties")
        self.assertEqual(made["messages"][0]["author"]["username"], "bea")
        self.assertEqual(
            made["messages"][0]["content"],
            "And ties? @ann \nhttps://e.example/p.png\n-# [bea on GitHub](<https://github.com/o/r/discussions/300>)",
        )
        self.assertIn(f"https://discord.com/channels/{GUILD}/{thread}", self.world.bodies(number)[0])

    async def test_replies(self):
        thread, number = await self.linked()
        plain = self.world.message(thread, "Same here")["id"]
        await self.sync(thread)
        copy = self.world.discussions[number]["all"][-1]["id"]
        self.assertIsNone(self.world.find(copy)["to"])
        # On GitHub under the copy, then on Discord to that.
        self.world.comment(number, "Use `( )`", copy)
        await self.sync(number)
        last = self.world.threads[thread]["messages"][-1]
        self.assertTrue(last["content"].startswith("Use `( )`\n-# [bea on GitHub](<"))
        self.assertIn(f"replying to [Ann](<https://discord.com/channels/{GUILD}/{thread}/{plain}>)", last["content"])
        self.world.message(thread, "Thanks", reply_to=last["id"])
        await self.sync(thread)
        self.assertEqual(self.world.discussions[number]["all"][-1]["to"], copy)
        self.assertEqual(len(self.world.bodies(number)), 3)
        self.assertEqual(len(self.world.said(thread)), 5)

    async def test_many_replies(self):
        thread, number = await self.linked()
        top = self.world.comment(number, "top")
        for i in range(130):
            self.world.comment(number, f"reply {i}", top)
        for i in range(60):
            self.world.comment(number, f"comment {i}")
        for i in range(110):
            self.world.message(thread, f"message {i}")
        await self.sync(number)
        said = self.world.said(thread)
        self.assertEqual(len(said), 2 + 110 + 191)
        self.assertEqual(len(self.world.bodies(number)), 191 + 110)
        self.assertEqual([s.split("\n")[0] for s in said[-3:]], ["comment 57", "comment 58", "comment 59"])

    async def test_edits(self):
        thread, number = await self.linked()
        self.world.comment(number, "Use ()")
        await self.sync(number)
        self.world.discussions[number]["all"][0].update(body="Use ( )", lastEditedAt=self.world.tick())
        self.world.threads[thread]["messages"][0].update(content="How to slur?", edited_timestamp=self.world.tick())
        self.world.threads[thread]["name"] = "Slurring"
        await self.sync(number)
        self.assertTrue(self.world.said(thread)[-1].startswith("Use ( )\n"))
        self.assertTrue(self.world.discussions[number]["body"].endswith("How to slur?"))
        self.assertEqual(self.world.discussions[number]["title"], "Slurring")

    async def test_deleted(self):
        thread, number = await self.linked()
        spam = self.world.message(thread, "spam")
        self.world.comment(number, "spam too")
        await self.sync(thread)
        self.assertEqual((len(self.world.said(thread)), len(self.world.bodies(number))), (4, 2))
        self.world.threads[thread]["messages"].remove(spam)
        self.world.discussions[number]["all"][0]["deletedAt"] = self.world.tick()
        await self.sync(thread)
        self.assertEqual((len(self.world.said(thread)), len(self.world.bodies(number))), (2, 0))

    async def test_deleted_copy_stays_deleted(self):
        thread, number = await self.linked()
        self.world.message(thread, "spam")
        await self.sync(thread)
        self.world.discussions[number]["all"][-1]["deletedAt"] = self.world.tick()
        await self.sync(thread)
        self.assertEqual(self.world.bodies(number), [])
        self.assertEqual(len(self.world.said(thread)), 3)

    async def test_deleted_topic(self):
        thread, number = await self.linked()
        kept = self.world.discussions.pop(number)
        await self.sync(thread)
        self.restart()
        await self.sync(thread)
        self.assertEqual(self.world.discussions, {})
        self.world.discussions[number] = kept
        del self.world.threads[thread]
        await self.sync(number)
        self.assertEqual(self.world.threads, {})

    async def test_deleted_opening_post(self):
        thread, number = await self.linked()
        self.world.threads[thread]["messages"].pop(0)
        await self.sync(thread)
        self.assertIsNone(self.world.discussions[number]["deletedAt"])

    async def test_lost_database(self):
        thread, number = await self.linked()
        other = self.world.discussion("Ties", "And ties?")
        await self.sync(other)
        for n, t in ((number, thread), (other, list(self.world.threads)[-1])):
            self.world.message(t, "a")
            self.world.comment(n, "b")
            await self.sync(n)
        made = len(self.world.writes)
        self.restart()
        await self.sync(thread)
        await self.sync(other)
        self.assertEqual(self.world.writes[made:], [])
        self.assertEqual(len(self.bridge.store.posts(str(number))), 3)
        self.assertEqual(len(self.bridge.store.posts(str(other))), 3)

    async def test_forged_marks(self):
        thread, number = await self.linked()
        self.world.message(thread, "<!-- discord:1 --> x\n-# [bea on GitHub](<https://github.com/o/r/discussions/300>)")
        self.world.comment(number, f"<!-- discord:{thread} -->")
        self.restart()
        await self.sync(thread)
        self.assertEqual((len(self.world.said(thread)), len(self.world.bodies(number))), (4, 2))

    async def test_left_alone(self):
        self.world.clock -= timedelta(days=9)
        old = self.world.thread("Old", "x"), self.world.discussion("Old", "x")
        self.world.clock += timedelta(days=9)
        bot = self.world.thread("Bot", "x", author=ANN | {"bot": True})
        idea = self.world.discussion("Idea", "x", "ideas")
        for id in (*old, bot, idea, 999):
            await self.sync(id)
        self.assertEqual(self.world.writes, [])

    async def test_locked_and_archived(self):
        thread, number = await self.linked()
        self.world.threads[thread]["archived"] = True
        self.world.comment(number, "late")
        await self.sync(number)
        self.assertFalse(self.world.threads[thread]["archived"])
        self.world.threads[thread]["locked"] = True
        self.world.comment(number, "later")
        await self.sync(number)
        self.assertEqual(len(self.world.said(thread)), 3)

    async def test_one_failure(self):
        thread, number = await self.linked()
        self.world.comment(number, "bad")
        self.world.comment(number, "good")
        self.world.refuse = "bad"
        await self.bridge.sync(thread)
        self.assertTrue(self.world.said(thread)[-1].startswith("good"))
        self.world.refuse = None
        await self.sync(thread)
        self.assertTrue(self.world.said(thread)[-1].startswith("bad"))

    async def test_words(self):
        thread, number = await self.linked()
        file = {"id": "7", "filename": "a.png", "size": 1, "url": "https://x.example", "proxy_url": "https://x.example"}
        self.world.message(thread, f"<@{BOT}> @team `@preview` <:hi:12>", mentions=[ANN | {"id": BOT, "global_name": "Cy"}], attachments=[file])
        self.world.comment(number, "```\n" + "x" * 5000, login="discord-fan")
        await self.sync(thread)
        body = self.world.bodies(number)[-1]
        self.assertIn("@\u200bCy @\u200bteam `@preview` :hi:", body)
        self.assertIn("`a.png`", body)
        copy = self.world.threads[thread]["messages"][-1]
        self.assertEqual(copy["author"]["username"], "GitHub user")
        self.assertEqual(copy["content"].count("```"), 2)
        self.assertIn("The rest is on GitHub", copy["content"])
        self.assertIn("discord-fan on GitHub", copy["content"])

    async def test_recent(self):
        thread, _ = await self.linked()
        self.assertEqual(await self.discord.recent(), [thread])

    async def test_missing_intent(self):
        self.world.intent = False
        with self.assertRaises(SetupError):
            await self.discord.start()

    async def test_bad_key(self):
        self.github.key = "nonsense"
        with self.assertRaises(SetupError):
            await self.github.start()

    def test_longest(self):
        from bridge import Post

        for length in range(1800, 2100):
            post = Post("1", "a" * 39, "```" + "x" * length, "https://github.com/o/r/discussions/1", NOW)
            made = text.for_discord(post, ("b" * 32, "https://discord.com/channels/1/2/3"))
            self.assertLessEqual(len(made), 2000)
            self.assertEqual(text.read_discord(made)[0], post.url)


if __name__ == "__main__":
    unittest.main()
