"""The words of the copies, and what the bot reads back from its own."""

import re

LIMIT = 2000  # characters in a Discord message

# Every copy says what it is a copy of, so that the bot can work that out again
# when its database is gone. On GitHub that is a comment at the very start,
# before anything that a person wrote; on Discord it is the link on the last line.
_COPY = re.compile(r"<!-- discord:(\d+) -->")
_NOTICE = re.compile(r"<!-- discord-thread:(\d+) -->")
_FOOTER = re.compile(r"(?:^|\n)-# [^\n]*?\]\(<(https://[^>\n]+)>\)[^\n]*$")
_ALSO = re.compile(r"This is also \[on GitHub\]\(<(https://[^>\n]+)>\)\.")


def shorten(text, limit):
    """At most `limit` characters, without leaving a code block open."""
    if len(text) <= limit - 4:
        return text + "\n```" if text.count("```") % 2 else text
    text = text[: limit - 6].rstrip() + " …"
    return text + "\n```" if text.count("```") % 2 else text


def outside_code(change, text):
    parts = re.split(r"(```.*?```|`[^`\n]+`)", text, flags=re.S)
    parts[::2] = map(change, parts[::2])
    return "".join(parts)


def quiet(text):
    """Breaks @names, which are other people on GitHub than on Discord. Code
    stays as it is: GitHub notifies nobody from there, and Typst imports have
    an @ that a reader wants to copy."""
    return outside_code(lambda part: re.sub(r"@(?=\w)", "@\u200b", part), text)


def plain(name):
    """A name without Markdown."""
    return quiet(re.sub(r"([\\`*_\[\]<>#|~])", r"\\\1", name))


def for_github(post):
    return f"<!-- discord:{post.id} -->\n**{plain(post.author)}** [on Discord]({post.url}):\n\n{quiet(post.body)}"


def pictures(text):
    """Pictures as bare addresses, of which Discord shows the picture."""
    text = re.sub(r"<!--.*?-->", "", text, flags=re.S)
    text = re.sub(r"!\[[^\]]*\]\(\s*<?([^\s)>]+)[^)]*\)", r"\1", text)
    return re.sub(r"<img\b[^>]*?\bsrc=[\"']([^\"']+)[\"'][^>]*>", r"\1", text)


def for_discord(post, parent=None):
    """`parent` is the name and the Discord address of what `post` replies to."""
    body = outside_code(pictures, post.body).strip()
    footer = f"-# [{plain(post.author)} on GitHub](<{post.url}>)"
    if parent:
        footer += f", replying to [{plain(parent[0])}](<{parent[1]}>)"
    room = LIMIT - len(footer) - 1
    if len(body) > room - 4:
        more = f"\n[The rest is on GitHub](<{post.url}>)"
        body = shorten(body, room - len(more)) + more
    return f"{shorten(body, room)}\n{footer}".strip()


def notice_for_github(thread, url):
    return f"<!-- discord-thread:{thread} -->\nThis is also [on Discord]({url}). Replies are copied both ways."


def notice_for_discord(url):
    return f"This is also [on GitHub](<{url}>)."


def read_github(body):
    """The Discord message that this is a copy of, and the thread that it is the
    notice of; None where it is neither."""
    copy, notice = _COPY.match(body), _NOTICE.match(body)
    return copy and copy[1], notice and notice[1]


def read_discord(content):
    """The same for a Discord message, as addresses on GitHub."""
    copy, notice = _FOOTER.search(content), _ALSO.fullmatch(content)
    return copy and copy[1], notice and notice[1]
