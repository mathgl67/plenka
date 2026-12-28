#!/usr/bin/env python3
# mdbook preprocessor of the French book (fr/book.toml): the no-break spaces
# French wants, so that no line starts with ":" or ends with "«". The sources
# keep ordinary spaces.
import json
import re
import sys

# What is left as it is: code, HTML tags, the targets of links.
KEPT = r"""
    ^[ >]*(?P<fence>```+|~~~+).*?^[ >]*(?P=fence)[ ]*$
  | (?P<tick>`+)(?!`).*?(?<!`)(?P=tick)(?!`)
  | </?[a-zA-Z][^>]*>
  | \]\([^)\s]*\)
"""
SPACES = r"""
    (?P<thin>(?<=\S)[ ](?=[;?!](?!\[)))
  | (?P<full>(?<=\S)[ ](?=[:»](?![-:])) | (?<=«)[ ](?=\S)
      | (?<=\S)[ ](?=%) | (?<=\d)[ ](?=(?:mm|cm|dpi|px|bits|Go|Mo)\b))
"""
RULE = re.compile(KEPT + "|" + SPACES, re.M | re.S | re.X)


def spaces(text):
    def one(m):
        if m["thin"]:
            return "\u202f"
        return "\u00a0" if m["full"] else m[0]
    return RULE.sub(one, text)


def walk(items):
    for item in items:
        chapter = item.get("Chapter") if isinstance(item, dict) else None
        if chapter:
            chapter["name"] = spaces(chapter["name"])
            chapter["content"] = spaces(chapter["content"])
            walk(chapter["sub_items"])


# "french.py supports html": every renderer is.
if len(sys.argv) == 1:
    _, book = json.loads(sys.stdin.buffer.read())
    walk(book["items"])
    sys.stdout.buffer.write(json.dumps(book).encode())
