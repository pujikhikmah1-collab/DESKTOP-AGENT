import json
import math
import os
import sys
import tempfile
import time
from datetime import datetime, timezone
from pathlib import Path
from urllib.request import Request, urlopen


SOURCE_URL = (
    "https://api.coingecko.com/api/v3/coins/markets"
    "?vs_currency=usd&order=market_cap_desc&per_page=5&page=1"
    "&sparkline=false&price_change_percentage=24h"
)
USER_AGENT = "FloworkOS-Crypto-Prices/1.0"
UPDATE_INTERVAL_SECONDS = 60 * 60


def parse_market_data(response_body):
    payload = json.loads(response_body)
    if not isinstance(payload, list):
        raise RuntimeError("CoinGecko response was not a list")

    coins = []
    for entry in payload:
        if not isinstance(entry, dict):
            raise RuntimeError("CoinGecko returned a malformed coin entry")
        coin_id = entry.get("id")
        symbol = entry.get("symbol")
        name = entry.get("name")
        price = entry.get("current_price")
        market_cap = entry.get("market_cap")
        rank = entry.get("market_cap_rank")
        change = entry.get("price_change_percentage_24h")
        if not all(isinstance(value, str) and value for value in (coin_id, symbol, name)):
            raise RuntimeError("CoinGecko returned a coin without its name or symbol")
        if isinstance(price, bool) or not isinstance(price, (int, float)):
            raise RuntimeError(f"CoinGecko returned no valid price for {coin_id}")
        if not math.isfinite(price) or price <= 0:
            raise RuntimeError(f"CoinGecko returned an invalid price for {coin_id}")
        if isinstance(market_cap, bool) or not isinstance(market_cap, (int, float)):
            raise RuntimeError(f"CoinGecko returned no valid market cap for {coin_id}")
        if not math.isfinite(market_cap) or market_cap <= 0:
            raise RuntimeError(f"CoinGecko returned an invalid market cap for {coin_id}")
        if isinstance(rank, bool) or not isinstance(rank, int) or rank < 1:
            raise RuntimeError(f"CoinGecko returned an invalid market-cap rank for {coin_id}")
        if change is not None and (
            isinstance(change, bool)
            or not isinstance(change, (int, float))
            or not math.isfinite(change)
        ):
            raise RuntimeError(f"CoinGecko returned an invalid 24-hour change for {coin_id}")
        coins.append(
            {
                "id": coin_id,
                "symbol": symbol.upper(),
                "name": name,
                "market_cap": int(market_cap),
                "market_cap_rank": rank,
                "current_price": float(price),
                "change_24h": None if change is None else float(change),
            }
        )

    coins.sort(key=lambda coin: coin["market_cap"], reverse=True)
    if len(coins) < 5:
        raise RuntimeError(f"CoinGecko returned only {len(coins)} valid coins; expected five")
    return coins[:5]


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
        print(f"Crypto price cache could not be read: {error}", file=sys.stderr)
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


def fetch_market_data():
    request = Request(SOURCE_URL, headers={"User-Agent": USER_AGENT, "Accept": "application/json"})
    with urlopen(request, timeout=30) as response:
        if response.status != 200:
            raise RuntimeError(f"CoinGecko returned HTTP {response.status}")
        body = response.read().decode("utf-8", "replace")
    return parse_market_data(body)


def output_path_from_arguments():
    configured_path = os.environ.get("FLOWORK_CRYPTO_PRICES_OUTPUT")
    if configured_path:
        return Path(configured_path)
    if "__file__" in globals() and len(sys.argv) == 2:
        return Path(sys.argv[1])
    raise SystemExit("set FLOWORK_CRYPTO_PRICES_OUTPUT or pass OUTPUT_JSON")


def main():
    output_path = output_path_from_arguments()
    previous = read_previous(output_path)
    now = int(time.time())
    next_update = previous.get("next_update_epoch")
    if isinstance(next_update, int) and not isinstance(next_update, bool) and next_update > now:
        print(f"Crypto prices are cached until {next_update}")
        return 0

    attempt = {
        "attempted_at_epoch": now,
        "next_update_epoch": now + UPDATE_INTERVAL_SECONDS,
        "source_url": SOURCE_URL,
    }
    try:
        coins = fetch_market_data()
    except (OSError, RuntimeError, UnicodeError, json.JSONDecodeError) as error:
        print(f"Crypto price update failed: {error}", file=sys.stderr)
        previous.update(attempt)
        previous["last_error"] = str(error)
        write_json_atomically(output_path, previous)
        return 1

    updated_at = datetime.fromtimestamp(now, timezone.utc).isoformat(timespec="seconds")
    payload = {
        **attempt,
        "updated_at": updated_at,
        "last_error": None,
        "coins": coins,
    }
    write_json_atomically(output_path, payload)
    print(f"Saved prices for {len(coins)} top-market-cap coins to {output_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
