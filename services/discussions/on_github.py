"""The GitHub half: discussions, over the GraphQL API, as a GitHub App."""

import asyncio
import time
from datetime import datetime

import jwt

import text
from bridge import Post, SetupError, Topic

AUTHOR = "author { __typename login avatarUrl(size: 128) }"
COMMENT = f"id url body createdAt lastEditedAt deletedAt {AUTHOR}"
REPLIES = f"pageInfo {{ hasNextPage endCursor }} nodes {{ {COMMENT} }}"

REPOSITORY = """query($owner: String!, $name: String!) {
  repository(owner: $owner, name: $name) {
    id
    discussionCategories(first: 100) { nodes { id slug } }
  }
}"""
# What changes when somebody does something, for the 50 latest discussions.
RECENT = """query($owner: String!, $name: String!) {
  repository(owner: $owner, name: $name) {
    discussions(first: 50, orderBy: {field: UPDATED_AT, direction: DESC}) {
      nodes {
        number title locked updatedAt lastEditedAt
        category { slug }
        comments(last: 30) { totalCount nodes { id updatedAt deletedAt replies { totalCount } } }
      }
    }
  }
}"""
TOPIC = f"""query($owner: String!, $name: String!, $number: Int!, $after: String) {{
  repository(owner: $owner, name: $name) {{
    discussion(number: $number) {{
      id number title url body createdAt lastEditedAt locked
      category {{ slug }}
      {AUTHOR}
      comments(first: 50, after: $after) {{
        pageInfo {{ hasNextPage endCursor }}
        nodes {{ {COMMENT} replies(first: 50) {{ {REPLIES} }} }}
      }}
    }}
  }}
}}"""
MORE_REPLIES = f"""query($id: ID!, $after: String) {{
  node(id: $id) {{ ... on DiscussionComment {{ replies(first: 100, after: $after) {{ {REPLIES} }} }} }}
}}"""
GONE = "query($id: ID!) { node(id: $id) { ... on DiscussionComment { deletedAt } } }"
CREATE = """mutation($input: CreateDiscussionInput!) {
  createDiscussion(input: $input) { discussion { id number url } }
}"""
UPDATE = "mutation($input: UpdateDiscussionInput!) { updateDiscussion(input: $input) { discussion { id } } }"
ADD = f"mutation($input: AddDiscussionCommentInput!) {{ addDiscussionComment(input: $input) {{ comment {{ {COMMENT} }} }} }}"
EDIT = "mutation($input: UpdateDiscussionCommentInput!) { updateDiscussionComment(input: $input) { comment { id } } }"
DELETE = "mutation($input: DeleteDiscussionCommentInput!) { deleteDiscussionComment(input: $input) { comment { id } } }"


class GitHubError(Exception):
    def __init__(self, message, kinds=()):
        super().__init__(message)
        self.kinds = kinds


def when(time):
    return datetime.fromisoformat(time)


class GitHub:
    def __init__(self, session, repository, app, key, places, api="https://api.github.com"):
        self.session, self.repository, self.app, self.key, self.api = session, repository, app, key, api
        self.owner = dict(zip(("owner", "name"), repository.split("/")))
        self.places = places  # category -> anything; those that are copied
        self.token, self.expires = None, 0

    async def start(self):
        """Signs in, and finds what it needs to know. Raises when it can't."""
        try:
            self.me = (await self._rest("GET", "/app"))["slug"]
        except (ValueError, jwt.PyJWTError) as error:
            raise SetupError(f"GITHUB_PRIVATE_KEY is not a whole private key: {error}") from None
        found = (await self.query(REPOSITORY, **self.owner))["repository"]
        self.id = found["id"]
        self.categories = {c["slug"]: c["id"] for c in found["discussionCategories"]["nodes"]}
        if missing := set(self.places) - set(self.categories):
            raise SetupError(f"{self.repository} has no discussion category {', '.join(sorted(missing))}")

    async def _rest(self, method, path, body=None):
        now = int(time.time())
        # A minute back, for clocks that differ.
        claim = jwt.encode({"iat": now - 60, "exp": now + 300, "iss": self.app}, self.key, "RS256")
        headers = {"Authorization": f"Bearer {claim}", "Accept": "application/vnd.github+json"}
        async with self.session.request(method, self.api + path, headers=headers, json=body) as response:
            if response.status >= 400:
                raise GitHubError(f"{method} {path}: {response.status} {(await response.text())[:300]}")
            return await response.json()

    async def query(self, query, **variables):
        if time.time() > self.expires:
            installation = await self._rest("GET", f"/repos/{self.repository}/installation")
            made = await self._rest(
                "POST", f"/app/installations/{installation['id']}/access_tokens", {"permissions": {"discussions": "write"}}
            )
            self.token, self.expires = made["token"], time.time() + 50 * 60  # of an hour
        for attempt in range(3):
            async with self.session.post(
                self.api + "/graphql",
                headers={"Authorization": f"Bearer {self.token}"},
                json={"query": query, "variables": variables},
            ) as response:
                # Told to slow down, before anything was done.
                if response.status in (403, 429) and "Retry-After" in response.headers and attempt < 2:
                    await asyncio.sleep(min(int(response.headers["Retry-After"]), 120))
                    continue
                if response.status == 401:
                    self.expires = 0
                if response.status >= 400:
                    raise GitHubError(f"GraphQL: {response.status} {(await response.text())[:300]}")
                answer = await response.json()
            if errors := answer.get("errors"):
                raise GitHubError("; ".join(e["message"] for e in errors), [e.get("type") for e in errors])
            return answer["data"]

    async def write(self, query, **about):
        # GitHub asks for a second between writes.
        await asyncio.sleep(self.pause)
        return await self.query(query, input=about)

    pause = 1

    def _post(self, node, reply_to=None):
        author = node["author"] or {"__typename": "User", "login": "ghost", "avatarUrl": None}
        bot = author["__typename"] == "Bot"
        mine = bot and author["login"] == self.me
        return Post(
            id=node["id"], author=author["login"], body=node["body"], url=node["url"], created=when(node["createdAt"]),
            version=node["lastEditedAt"] or "", avatar=author["avatarUrl"], reply_to=reply_to, mine=mine, bot=bot,
            copy_of=text.read_github(node["body"])[0] if mine else None,
        )  # fmt: skip

    async def recent(self):
        """Discussion -> something that differs after a change."""
        found = (await self.query(RECENT, **self.owner))["repository"]["discussions"]["nodes"]
        return {str(d["number"]): str(d) for d in found if d["category"]["slug"] in self.places}

    async def topic(self, id):
        after, posts, replies = None, [], []
        while True:
            try:
                found = await self.query(TOPIC, **self.owner, number=int(id), after=after)
            except GitHubError as error:
                if error.kinds == ["NOT_FOUND"]:
                    return None
                raise
            node = found["repository"]["discussion"]
            if not node:
                return None
            for comment in node["comments"]["nodes"]:
                page = comment["replies"]
                nodes = list(page["nodes"])
                while page["pageInfo"]["hasNextPage"]:
                    more = await self.query(MORE_REPLIES, id=comment["id"], after=page["pageInfo"]["endCursor"])
                    page = more["node"]["replies"]
                    nodes += page["nodes"]
                if not comment["deletedAt"]:
                    posts.append(self._post(comment))
                replies += [self._post(n, comment["id"]) for n in nodes if not n["deletedAt"]]
            if not node["comments"]["pageInfo"]["hasNextPage"]:
                break
            after = node["comments"]["pageInfo"]["endCursor"]
        first = self._post(node)
        notices = (text.read_github(p.body)[1] for p in posts if p.mine)
        slug = node["category"]["slug"]
        return Topic(
            id=str(node["number"]), title=node["title"], place=slug if slug in self.places else None,
            created=first.created, locked=node["locked"],
            posts=[first] + sorted(posts + replies, key=lambda p: p.created),
            other=first.copy_of or next(filter(None, notices), None),
        )  # fmt: skip

    async def create(self, place, title, post):
        """Makes a topic. Returns its id, that of its opening post, and its address."""
        about = {"repositoryId": self.id, "categoryId": self.categories[place]}
        made = await self.write(CREATE, **about, title=text.quiet(title), body=text.for_github(post))
        made = made["createDiscussion"]["discussion"]
        return str(made["number"]), made["id"], made["url"]

    async def notice(self, topic, thread, url):
        await self.write(ADD, discussionId=topic.posts[0].id, body=text.notice_for_github(thread, url))

    async def reply(self, topic, post, parent, target):
        """`target` is the post of this side that `parent` is the same as."""
        about = {"discussionId": topic.posts[0].id, "body": text.for_github(post)}
        # Replies are one level deep, and one to the opening post is a comment.
        if target and target is not topic.posts[0]:
            about["replyToId"] = target.reply_to or target.id
        made = await self.write(ADD, **about)
        return self._post(made["addDiscussionComment"]["comment"], about.get("replyToId"))

    async def edit(self, topic, id, post, parent, target):
        if id == topic.posts[0].id:
            await self.write(UPDATE, discussionId=id, body=text.for_github(post))
        else:
            await self.write(EDIT, commentId=id, body=text.for_github(post))

    async def rename(self, topic, title):
        await self.write(UPDATE, discussionId=topic.posts[0].id, title=text.quiet(title))

    async def delete(self, topic, id):
        await self.write(DELETE, id=id)

    async def gone(self, topic, id):
        try:
            node = (await self.query(GONE, id=id))["node"]
        except GitHubError as error:
            if error.kinds == ["NOT_FOUND"]:
                return True
            raise
        return not node or bool(node["deletedAt"])
