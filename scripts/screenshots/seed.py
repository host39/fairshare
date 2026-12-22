"""Seeds demo data for the README screenshots through the public API.

The server must run with SIGNUP_MODE=open and send its mail to Mailpit (MAILPIT_URL, by default
http://localhost:8025). BASE_URL defaults to http://localhost:3000. Prints the ids of the two
groups it creates.
"""
import json
import os
import re
import time
import urllib.parse
import urllib.request

API = os.environ.get("BASE_URL", "http://localhost:3000")
MAILPIT = os.environ.get("MAILPIT_URL", "http://localhost:8025")


def call(method, path, body=None, token=None):
    headers = {"Content-Type": "application/json"}
    if token:
        headers["Authorization"] = "Bearer " + token
    data = None if body is None else json.dumps(body).encode()
    req = urllib.request.Request(API + path, data=data, method=method, headers=headers)
    with urllib.request.urlopen(req) as res:
        return json.loads(res.read() or b"null")


def latest(email):
    query = urllib.parse.quote(f"to:{email}")
    with urllib.request.urlopen(f"{MAILPIT}/api/v1/search?query={query}") as res:
        mail = json.loads(res.read())["messages"][0]["ID"]
    with urllib.request.urlopen(f"{MAILPIT}/api/v1/message/{mail}") as res:
        return re.search(r"\b[A-Z0-9]{4}-[A-Z0-9]{4}\b", json.loads(res.read())["Text"])[0]


def login(email, name):
    call("POST", "/api/auth/email/start", {"email": email})
    time.sleep(1)
    token = call("POST", "/api/auth/email/verify", {"email": email, "code": latest(email)})["data"]["token"]
    call("POST", "/api/v1/join", {}, token)
    return {"token": token, "user": call("PATCH", "/api/v1/me", {"name": name}, token)["data"]}


ada = login("ada@example.com", "Ada Lovelace")
T = ada["token"]
me = ada["user"]["id"]
call("PATCH", "/api/v1/me", {"defaultCurrency": "EUR", "avatarColor": "#00897B"}, T)
g = call("POST", "/api/v1/groups", {
    "name": "Lisbon trip", "kind": "trip", "emoji": "✈️", "color": "#00897B", "defaultCurrency": "EUR",
    "members": [
        {"email": "ben@example.com", "name": "Ben Carter"},
        {"email": "cleo@example.com", "name": "Cleo Nakamura"},
        {"name": "Dev Patel"},
    ],
}, T)["data"]
ids = {m["name"].split()[0]: m["id"] for m in g["members"]}
ids["Ada"] = me
everyone = [{"userId": i} for i in ids.values()]


def exp(desc, total, payer, cat, date, splits=None, method="equal", group=g["id"], items=None, tax=0, tip=0, currency="EUR"):
    body = {
        "groupId": group, "description": desc, "currency": currency, "total": total, "category": cat, "date": date,
        "splitMethod": method, "payers": [{"userId": ids[payer], "amount": total}],
    }
    if items:
        body.update(items=items, tax=tax, tip=tip)
    else:
        body["splits"] = splits or everyone
    return call("POST", "/api/v1/expenses", body, T)["data"]


exp("Flights to Lisbon", 64000, "Ada", "travel.flights", "2026-10-02")
exp("Apartment in the old town", 92000, "Ben", "travel.lodging", "2026-10-03")
exp("Tram 28 day passes", 2560, "Cleo", "transport.transit", "2026-10-04")
exp("Custard tarts", 1240, "Dev", "food.coffee", "2026-10-04")
exp("Dinner at the market", 13240, "Ada", "food.dining", "2026-10-05", method="itemized", items=[
    {"name": "Grilled octopus", "amount": 2800, "userIds": [ids["Ada"], ids["Ben"]]},
    {"name": "Salt cod", "amount": 2400, "userIds": [ids["Cleo"]]},
    {"name": "Seafood rice", "amount": 4200, "userIds": [ids["Dev"], ids["Ada"]]},
    {"name": "Wine", "amount": 2600, "userIds": list(ids.values())},
], tax=640, tip=600)
exp("Day trip to the coast", 18000, "Ben", "travel.activities", "2026-10-06", method="shares", splits=[
    {"userId": ids["Ada"], "value": "1"},
    {"userId": ids["Ben"], "value": "2"},
    {"userId": ids["Cleo"], "value": "1"},
    {"userId": ids["Dev"], "value": "2"},
])
exp("Groceries", 5420, "Cleo", "food.groceries", "2026-10-07")
exp("Live music night", 9600, "Dev", "entertainment.music", "2026-10-08", method="percent", splits=[
    {"userId": ids["Ada"], "value": "25"},
    {"userId": ids["Ben"], "value": "25"},
    {"userId": ids["Cleo"], "value": "25"},
    {"userId": ids["Dev"], "value": "25"},
])
call("POST", "/api/v1/payments", {
    "groupId": g["id"], "fromUserId": ids["Dev"], "toUserId": me, "amount": 10000, "currency": "EUR", "date": "2026-10-12",
}, T)

flat = call("POST", "/api/v1/groups", {
    "name": "Flat 4B", "kind": "home", "emoji": "🏠", "color": "#3949AB", "defaultCurrency": "EUR",
    "members": [{"email": "ben@example.com"}],
}, T)["data"]
two = [{"userId": me}, {"userId": ids["Ben"]}]
for date in ("2026-09-01", "2026-10-01", "2026-11-01"):
    exp("Rent", 180000, "Ada", "home.rent", date, splits=two, group=flat["id"])
exp("Electricity", 9650, "Ben", "home.utilities", "2026-11-12", splits=two, group=flat["id"])
exp("Internet", 4500, "Ada", "home.internet", "2026-11-15", splits=two, group=flat["id"])
exp("Cleaning supplies", 2380, "Ben", "home.supplies", "2026-11-18", splits=two, group=flat["id"])
exp("Coffee", 980, "Ada", "food.coffee", "2026-11-20", splits=[{"userId": me}, {"userId": ids["Cleo"]}], group=None)
print(json.dumps({"lisbon": g["id"], "flat": flat["id"]}))
