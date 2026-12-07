"""Published popularity snapshots for upstream repositories and npm packages."""
import csv
from dataclasses import dataclass
from datetime import date
from pathlib import Path
from urllib.parse import urlsplit


@dataclass(frozen=True)
class Popularity:
    metric: str
    value: int
    source: str
    sample: str
    observed: str
    start: str
    end: str

    @property
    def amount(self):
        return f"{self.value:,}".replace(",", " ")

    def manifest(self):
        return {key: value for key, value in vars(self).items() if value or key == "value"}


def load(path: Path):
    results = {}
    with path.open(encoding="utf-8", newline="") as file:
        for row in csv.DictReader(file, delimiter="\t"):
            key = (row.pop("scope"), row.pop("id"))
            row["value"] = int(row["value"])
            score = Popularity(**row)
            host = {"stars": "github.com", "npm": "api.npmjs.org"}.get(score.metric)
            source = urlsplit(score.source)
            if (key in results or not host or source.scheme != "https"
                    or source.netloc != host or score.value < 0):
                raise ValueError(f"Invalid popularity snapshot for {key}")
            date.fromisoformat(score.observed)
            if score.metric == "npm":
                days = date.fromisoformat(score.end) - date.fromisoformat(score.start)
                if days.days != 6 or not score.sample:
                    raise ValueError(f"Expected a full npm week for {key}")
            elif score.start or score.end:
                raise ValueError(f"Unexpected period for GitHub snapshot {key}")
            results[key] = score
    return results


def order(score, title):
    if score is None:
        return 2, 0, title.casefold()
    return (0 if score.metric == "stars" else 1), -score.value, title.casefold()
