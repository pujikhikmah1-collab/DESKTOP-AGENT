import json
import os
import re
import sys
import tempfile
from datetime import datetime, timezone
from html.parser import HTMLParser
from pathlib import Path
from urllib.request import Request, urlopen


SOURCE_URL = "https://github.com/trending?since=daily"
USER_AGENT = "FloworkOS-GitHub-Trending/1.0"
DAILY_STARS = re.compile(r"([\d,]+)\s+stars?\s+today", re.IGNORECASE)


class TrendingParser(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.repositories = []
        self.current = None
        self.in_heading = False
        self.capture = None
        self.capture_depth = 0

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if tag == "article" and "Box-row" in attrs.get("class", "").split():
            self.current = {
                "full_name": "",
                "description_parts": [],
                "language_parts": [],
                "text_parts": [],
            }
            self.in_heading = False
            self.capture = None
            self.capture_depth = 0
            return
        if self.current is None:
            return

        if self.capture is not None:
            self.capture_depth += 1
        elif tag == "p":
            self.capture = "description"
            self.capture_depth = 1
        elif tag == "span" and attrs.get("itemprop") == "programmingLanguage":
            self.capture = "language"
            self.capture_depth = 1

        if tag == "h2":
            self.in_heading = True
        elif tag == "a" and self.in_heading:
            href = attrs.get("href", "")
            parts = href.strip("/").split("/")
            if len(parts) == 2 and all(parts):
                self.current["full_name"] = "/".join(parts)

    def handle_endtag(self, tag):
        if self.current is None:
            return
        if self.capture is not None:
            if self.capture_depth == 1 and (
                (self.capture == "description" and tag == "p")
                or (
                    self.capture == "language"
                    and tag == "span"
                )
            ):
                self.capture = None
                self.capture_depth = 0
            else:
                self.capture_depth = max(0, self.capture_depth - 1)
        if tag == "h2":
            self.in_heading = False
        if tag == "article":
            self._finish_repository()

    def handle_data(self, data):
        if self.current is None:
            return
        self.current["text_parts"].append(data)
        if self.capture == "description":
            self.current["description_parts"].append(data)
        elif self.capture == "language":
            self.current["language_parts"].append(data)

    def _finish_repository(self):
        full_name = self.current["full_name"]
        article_text = " ".join(" ".join(self.current["text_parts"]).split())
        stars_match = DAILY_STARS.search(article_text)
        if full_name and stars_match:
            self.repositories.append(
                {
                    "full_name": full_name,
                    "url": f"https://github.com/{full_name}",
                    "description": " ".join(
                        " ".join(self.current["description_parts"]).split()
                    ),
                    "language": " ".join(
                        " ".join(self.current["language_parts"]).split()
                    )
                    or "Unknown",
                    "stars_today": int(stars_match.group(1).replace(",", "")),
                }
            )
        self.current = None


def read_previous(path):
    try:
        with path.open(encoding="utf-8") as cache_file:
            previous = json.load(cache_file)
        if not isinstance(previous, dict):
            raise ValueError("cache root must be a JSON object")
        return previous
    except FileNotFoundError:
        return {}
    except (OSError, json.JSONDecodeError, ValueError) as error:
        print(f"GitHub trending cache could not be read: {error}", file=sys.stderr)
        return {}


def write_json_atomically(path, payload):
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary_path = None
    try:
        with tempfile.NamedTemporaryFile(
            mode="w",
            encoding="utf-8",
            dir=path.parent,
            prefix=f".{path.name}.",
            suffix=".tmp",
            delete=False,
        ) as temporary_file:
            temporary_path = Path(temporary_file.name)
            os.fchmod(temporary_file.fileno(), 0o600)
            json.dump(payload, temporary_file, ensure_ascii=False, indent=2)
            temporary_file.write("\n")
            temporary_file.flush()
            os.fsync(temporary_file.fileno())
        os.replace(temporary_path, path)
    finally:
        if temporary_path is not None and temporary_path.exists():
            temporary_path.unlink()


def fetch_trending():
    request = Request(SOURCE_URL, headers={"User-Agent": USER_AGENT})
    with urlopen(request, timeout=30) as response:
        if response.status != 200:
            raise RuntimeError(f"GitHub returned HTTP {response.status}")
        page = response.read().decode("utf-8", "replace")

    parser = TrendingParser()
    parser.feed(page)
    repositories = parser.repositories[:5]
    if not repositories:
        raise RuntimeError("GitHub Trending page contained no parseable repositories")
    return repositories


def main():
    output_argument = os.environ.get("FLOWORK_GITHUB_TRENDING_OUTPUT")
    if not output_argument:
        if "__file__" in globals() and len(sys.argv) == 2:
            output_argument = sys.argv[1]
        elif "__file__" not in globals() and len(sys.argv) == 1:
            output_argument = sys.argv[0]
        else:
            raise SystemExit("usage: github_trending_update.py OUTPUT_JSON")

    output_path = Path(output_argument)
    previous = read_previous(output_path)
    today = datetime.now(timezone.utc).date().isoformat()
    if previous.get("attempted_on") == today:
        print(f"GitHub Trending was already checked on {today}")
        return 0

    try:
        repositories = fetch_trending()
    except (OSError, RuntimeError, UnicodeError) as error:
        print(f"GitHub Trending update failed: {error}", file=sys.stderr)
        previous.update(
            {
                "attempted_on": today,
                "last_error": str(error),
                "source_url": SOURCE_URL,
            }
        )
        write_json_atomically(output_path, previous)
        return 1

    now = datetime.now(timezone.utc).isoformat(timespec="seconds")
    payload = {
        "source_url": SOURCE_URL,
        "attempted_on": today,
        "updated_at": now,
        "last_error": None,
        "repositories": repositories,
    }
    write_json_atomically(output_path, payload)
    print(f"Saved {len(repositories)} GitHub Trending repositories to {output_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
