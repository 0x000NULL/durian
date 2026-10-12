"""Mirror wiki.neogeodev.org (public domain) wikitext: every non-redirect page in ns 0."""
import json, os, re, sys, time, urllib.parse, urllib.request

API = "https://wiki.neogeodev.org/api.php"
OUT = sys.argv[1]
os.makedirs(OUT, exist_ok=True)


def get(params):
    url = API + "?" + urllib.parse.urlencode({**params, "format": "json"})
    for attempt in range(5):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "durian-ref-mirror"}), timeout=60) as r:
                return json.load(r)
        except Exception as e:
            print("retry", e, file=sys.stderr)
            time.sleep(2 + attempt * 3)
    raise SystemExit("failed " + url)


titles = []
cont = {}
while True:
    d = get({"action": "query", "list": "allpages", "aplimit": 500, "apfilterredir": "nonredirects", **cont})
    titles += [p["title"] for p in d["query"]["allpages"]]
    if "continue" not in d:
        break
    cont = d["continue"]
print(len(titles), "pages", file=sys.stderr)

for i in range(0, len(titles), 50):
    batch = titles[i:i + 50]
    d = get({"action": "query", "prop": "revisions", "rvprop": "content", "rvslots": "main", "titles": "|".join(batch)})
    for p in d["query"]["pages"].values():
        revs = p.get("revisions")
        if not revs:
            continue
        text = revs[0]["slots"]["main"].get("*", "")
        name = re.sub(r'[<>:"/\\|?*]', "_", p["title"]) + ".wiki"
        with open(os.path.join(OUT, name), "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
    time.sleep(0.5)
print("done", file=sys.stderr)
