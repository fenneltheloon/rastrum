"""Runs the sync against a pretended Discord and GitHub.

python3 -m unittest discover services/discussions
"""

import re
import unittest
from datetime import datetime, timedelta, timezone

import sync

NOW = datetime(2027, 1, 10, tzinfo=timezone.utc)
HELP = sync.FORUMS["q-a"]
SHOW = sync.FORUMS["show-and-tell"]
BOT = "999"


def flake(age, n=0):
    return str((int((NOW - age).timestamp() * 1000) - sync.DISCORD_EPOCH << 22) + n)


class World:
    """Both services, as their HTTP interfaces see them."""

    def __init__(self):
        self.threads, self.messages, self.discussions = [], {}, []
        self.count = 0
        self.fail = None

    def thread(self, name, text, age=timedelta(hours=1), forum=HELP, author=None, **more):
        self.count += 1
        id = flake(age, self.count)
        self.threads.append({"id": id, "name": name, "parent_id": forum})
        author = author or {"id": "5", "username": "ann", "global_name": "Ann"}
        self.messages[id] = [{"id": id, "content": text, "author": author, **more}]
        return id

    def discussion(self, title, body, age=timedelta(hours=1), category="q-a"):
        number = 300 + len(self.discussions)
        self.discussions.append({
            "id": f"D{number}", "number": number, "title": title, "body": body,
            "url": f"https://github.com/o/r/discussions/{number}",
            "createdAt": (NOW - age).strftime("%Y-%m-%dT%H:%M:%SZ"),
            "author": {"login": "bea"}, "category": {"slug": category}, "comments": {"nodes": []},
        })
        return self.discussions[-1]

    def discord(self, method, path, body=None):
        if path == "/users/@me":
            return {"id": BOT}
        if path.endswith("/threads/active"):
            return {"threads": self.threads + [{"id": flake(timedelta(0)), "name": "x", "parent_id": "1"}]}
        if found := re.fullmatch(r"/channels/(\d+)/messages\?limit=100&after=(\d+)", path):
            return [m for m in reversed(self.messages[found[1]]) if int(m["id"]) > int(found[2])]
        me = {"id": BOT, "username": "Rastrum", "bot": True}
        if found := re.fullmatch(r"/channels/(\d+)/threads", path):
            assert body["message"]["allowed_mentions"] == {"parse": []}
            assert len(body["name"]) <= 100 and len(body["message"]["content"]) <= 2000
            return {"id": self.thread(body["name"], body["message"]["content"], timedelta(0), found[1], me)}
        found = re.fullmatch(r"/channels/(\d+)/messages", path)
        if self.fail == "reply":
            raise RuntimeError("Discord is down")
        self.count += 1
        self.messages[found[1]].append({"id": flake(timedelta(0), self.count), "author": me, **body})
        return {}

    def github(self, method, path, body=None):
        query, variables = body["query"], body["variables"]
        if "createDiscussion" in query:
            about = variables["input"]
            made = self.discussion(about["title"], about["body"], timedelta(0), about["categoryId"][2:])
            return {"data": {"createDiscussion": {"discussion": made}}}
        if "addDiscussionComment" in query:
            if self.fail == "comment":
                return {"errors": [{"message": "GitHub is down"}]}
            about = variables["input"]
            found = next(d for d in self.discussions if d["id"] == about["discussionId"])
            found["comments"]["nodes"].append({"body": about["body"]})
            return {"data": {}}
        return {"data": {"repository": {
            "id": "R", "discussionCategories": {"nodes": [{"id": "C-" + s, "slug": s} for s in sync.FORUMS]},
            "discussions": {"nodes": list(reversed(self.discussions))},
        }}}

    def run(self, **options):
        said = []
        failed = sync.sync(
            sync.Discord(self.discord), sync.GitHub(self.github, "o/r"), NOW, say=said.append, **options
        )
        return failed, said


class Sync(unittest.TestCase):
    def setUp(self):
        self.world = World()

    def settled(self):
        """Another run finds nothing to do."""
        self.assertEqual(self.world.run(), (0, []))

    def test_discussion_to_discord(self):
        made = self.world.discussion("A slur", "How? @everyone <!-- x -->", category="show-and-tell")
        self.assertEqual(self.world.run()[0], 0)
        [thread] = self.world.threads
        self.assertEqual((thread["name"], thread["parent_id"]), ("A slur", SHOW))
        text = self.world.messages[thread["id"]][0]["content"]
        self.assertIn(made["url"], text)
        self.assertNotIn("<!--", text)
        self.assertIn(thread["id"], made["comments"]["nodes"][0]["body"])
        self.settled()

    def test_discord_to_discussion(self):
        id = self.world.thread(
            "Ties @bea", "Hi <@7>, @bob", mentions=[{"id": "7", "username": "cy"}], attachments=[{}]
        )
        self.assertEqual(self.world.run()[0], 0)
        [made] = self.world.discussions
        self.assertEqual(made["category"]["slug"], "q-a")
        self.assertIn(sync.Discord.url(id), made["body"])
        self.assertIn("**Ann**", made["body"])
        self.assertIn("1 attached file:", made["body"])
        self.assertIsNone(re.search(r"@\w", made["title"] + made["body"]))
        self.assertIn(made["url"], self.world.messages[id][1]["content"])
        self.settled()

    def test_code_keeps_its_at_signs(self):
        code = '```typ\n#import "@local/rastrum:0.1.0"\n``` and `@preview`'
        self.assertEqual(sync.quiet(code + " @bob"), code + " @\u200bbob")

    def test_old_topics_and_other_categories_stay(self):
        self.world.discussion("Old", "", timedelta(days=8))
        self.world.discussion("News", "", category="announcements")
        self.world.thread("Old", "", timedelta(days=8))
        self.settled()

    def test_linked_by_hand(self):
        made = self.world.discussion("A", "")
        id = self.world.thread("A", f"Also {made['url']}")
        made["body"] = f"Also {sync.Discord.url(id)}"
        self.settled()

    def test_a_link_in_a_reply_is_only_a_reference(self):
        id = self.world.thread("B", "Help")
        self.world.messages[id].append({
            "id": flake(timedelta(0)), "author": {"id": "6", "username": "dee"},
            "content": "See https://github.com/o/r/discussions/12",
        })
        self.world.run()
        self.assertEqual(len(self.world.discussions), 1)
        self.settled()

    def test_goes_on_where_it_stopped(self):
        self.world.discussion("A", "")
        self.world.fail = "comment"
        self.assertEqual(self.world.run()[0], 1)
        self.world.fail = None
        self.assertEqual(self.world.run()[0], 0)
        self.assertEqual(len(self.world.threads), 1)
        self.settled()

        self.world.thread("B", "")
        self.world.fail = "reply"
        self.assertEqual(self.world.run()[0], 1)
        self.world.fail = None
        self.assertEqual(self.world.run()[0], 0)
        self.assertEqual(len(self.world.discussions), 2)
        self.settled()

    def test_long_text_fits(self):
        self.world.discussion("t" * 200, "```\n" + "x" * 5000)
        self.assertEqual(self.world.run()[0], 0)
        text = self.world.messages[self.world.threads[0]["id"]][0]["content"]
        self.assertEqual(text.count("```"), 2)

    def test_dry_run_writes_nothing(self):
        self.world.discussion("A", "")
        self.world.thread("B", "")
        failed, said = self.world.run(dry_run=True)
        self.assertEqual((failed, len(said)), (0, 2))
        self.assertEqual((len(self.world.threads), len(self.world.discussions)), (1, 1))


if __name__ == "__main__":
    unittest.main()
