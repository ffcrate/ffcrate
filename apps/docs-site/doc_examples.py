"""Code regions included in the docs and checked by Cargo."""

from functools import lru_cache
from pathlib import Path
import re
from textwrap import dedent


@lru_cache(maxsize=None)
def regions(filename):
    return read_regions(Path(__file__).with_name("examples") / filename)


@lru_cache(maxsize=None)
def read_regions(source):
    pattern = r"^ *// docs:([\w-]+)\n(.*?)^ *// docs:end$"
    parts = re.findall(pattern, source.read_text(encoding="utf-8"), flags=re.M | re.S)
    examples = {name: dedent(body).strip() for name, body in parts}
    if not examples or len(examples) != len(parts):
        raise ValueError(f"{source}: missing or duplicate example region")
    return examples
