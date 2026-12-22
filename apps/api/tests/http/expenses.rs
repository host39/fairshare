use axum::http::Method;
use jiff::SignedDuration;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::support::{Server, TestResult, expense, text};

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn an_edit_of_an_old_version_is_refused(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let ada = server.person("Ada").await;
    let ben = server.person("Ben").await;
    let group = server.group(&ada, "Flat", &["ben"]).await;
    let people = [ada.id.as_str(), ben.id.as_str()];
    let first = server.expense(&group, 3000, &ada, &people).await;
    let path = format!("/expenses/{}", text(&first["id"]));
    let edit = |total: i64, version: &Value| {
        let mut input = expense(Some(&group), total, &ada.id, &people);
        input["updatedAt"] = version.clone();
        input
    };
    let put = |token: String, body: Value| {
        let (server, path) = (&server, &path);
        async move { server.call(Method::PUT, path, &token, body).await }
    };

    server.clock.advance(SignedDuration::from_millis(1));
    let body = edit(4000, &first["updatedAt"]);
    let saved = put(ben.token.clone(), body.clone()).await.json(200)["data"].clone();
    assert_ne!(saved["updatedAt"], first["updatedAt"]);
    server.clock.advance(SignedDuration::from_millis(1));

    // The same edit again, as a client sends it when it never saw the answer.
    let again = put(ben.token.clone(), body).await.json(200);
    assert_eq!(again["data"]["updatedAt"], saved["updatedAt"]);

    let old = edit(5000, &first["updatedAt"]);
    assert_eq!(
        put(ada.token.clone(), old).await.json(409)["code"],
        "CONFLICT"
    );
    let vague = put(ada.token.clone(), edit(5000, &json!("yesterday"))).await;
    assert_eq!(vague.json(400)["field"], "updatedAt");
    let read = server.get(&path, &ada.token).await;
    assert_eq!(read["data"]["updatedAt"], saved["updatedAt"]);
    put(ada.token.clone(), edit(5000, &saved["updatedAt"]))
        .await
        .json(200);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn amounts_are_integers_and_split_values_text(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let ada = server.person("Ada").await;
    let ben = server.person("Ben").await;
    let group = server.group(&ada, "Flat", &["ben"]).await;
    let mut input = expense(Some(&group), 9000, &ada.id, &[&ada.id, &ben.id]);
    input["splitMethod"] = json!("percent");
    input["splits"][0]["value"] = json!("33.33");
    input["splits"][1]["value"] = json!("66.67");
    let booked = server.post("/expenses", &ada.token, input.clone()).await;
    let shares = booked["data"]["shares"].as_array().expect("shares");
    let mut values: Vec<&str> = shares.iter().filter_map(|s| s["value"].as_str()).collect();
    values.sort_unstable();
    assert_eq!(values, ["33.33", "66.67"]);

    for (field, value) in [("total", json!(10.5)), ("total", json!("9000"))] {
        let mut wrong = input.clone();
        wrong[field] = value;
        let reply = server
            .call(Method::POST, "/expenses", &ada.token, wrong)
            .await;
        assert_eq!(reply.json(400)["field"], field);
    }
    let mut wrong = input;
    wrong["splits"][1]["value"] = json!(66.67);
    let reply = server
        .call(Method::POST, "/expenses", &ada.token, wrong)
        .await;
    assert_eq!(reply.json(400)["field"], "splits[1].value");
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn malformed_ids_name_their_field(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let ada = server.person("Ada").await;
    let me = ada.id.as_str();
    let local = Uuid::new_v4().to_string();
    let ben = Uuid::new_v4().to_string();
    let plain = expense(None, 3000, me, &[me, me]);
    let change = |path: &str, value: Value| {
        let mut input = plain.clone();
        *input.pointer_mut(path).expect("field") = value;
        input
    };
    let mut itemized = plain.clone();
    itemized["splitMethod"] = json!("itemized");
    itemized["items"] = json!([{ "name": "Bread", "amount": 3000, "userIds": [me, "x"] }]);
    let person = json!({ "id": local, "name": "Ada" });
    let bundle = |field: &str, entries: Value| {
        let mut bundle = json!({ "meId": local, "people": [person] });
        bundle[field] = entries;
        bundle
    };
    let mut kept = expense(None, 3000, &local, &[&local]);
    kept["id"] = json!(Uuid::new_v4());
    let mut broken = kept.clone();
    broken["payers"][0]["userId"] = json!("x");
    let mut nameless = kept.clone();
    nameless["id"] = Value::Null;
    let mut misspelled = kept.clone();
    misspelled["kind"] = json!("paymnet");
    let group = json!({ "id": Uuid::new_v4(), "name": "Trip" });
    let mut crowded = group.clone();
    crowded["memberIds"] = json!(["x"]);

    for (path, body, field) in [
        (
            "/expenses",
            change("/splits/1/userId", json!("x")),
            "splits[1].userId",
        ),
        (
            "/expenses",
            change("/payers/0/userId", json!("x")),
            "payers[0].userId",
        ),
        ("/expenses", itemized, "items[0].userIds[1]"),
        ("/reminders", json!({ "userId": "x" }), "userId"),
        (
            "/import",
            bundle("people", json!([person, { "id": "x", "name": ben }])),
            "people[1].id",
        ),
        (
            "/import",
            bundle("expenses", json!([kept, broken])),
            "expenses[1]",
        ),
        (
            "/import",
            bundle("expenses", json!([nameless])),
            "expenses[0].id",
        ),
        (
            "/import",
            bundle("expenses", json!([kept, misspelled])),
            "expenses[1].kind",
        ),
        (
            "/import",
            bundle("categories", json!([{ "name": "Pets" }])),
            "categories[0].id",
        ),
        (
            "/import",
            bundle("groups", json!([group, crowded])),
            "groups[1].memberIds[0]",
        ),
    ] {
        let reply = server.call(Method::POST, path, &ada.token, body).await;
        assert_eq!(reply.json(400)["field"], field, "{}", reply.text());
    }
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn lists_are_paged(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let ada = server.person("Ada").await;
    let ben = server.person("Ben").await;
    let group = server.group(&ada, "Flat", &["ben"]).await;
    server.group(&ada, "Trip", &[]).await;
    server.group(&ada, "Club", &[]).await;
    let booked = server
        .expense(&group, 3000, &ada, &[&ada.id, &ben.id])
        .await;
    let comments = format!("/expenses/{}/comments", text(&booked["id"]));
    for note in 1..=12 {
        server.clock.advance(SignedDuration::from_secs(1));
        let body = json!({ "body": format!("Note {note}") });
        server.post(&comments, &ada.token, body).await;
    }
    for name in ["Cy", "Dan"] {
        server
            .post("/friends", &ada.token, json!({ "name": name }))
            .await;
    }
    let invites = format!("/groups/{group}/invites");
    for _ in 0..2 {
        server.post(&invites, &ada.token, Value::Null).await;
    }

    let last = server
        .get(&format!("{comments}?limit=10&offset=10"), &ben.token)
        .await;
    assert_eq!(last["total"], 12);
    assert_eq!(last["items"].as_array().expect("items").len(), 2);
    assert_eq!(last["items"][1]["body"], "Note 12");

    for (path, total) in [
        (comments.as_str(), 12),
        ("/groups", 3),
        ("/friends", 3),
        (&invites, 2),
    ] {
        for (query, expected) in [("", total), ("?limit=2&offset=1", 2.min(total - 1))] {
            let page = server.get(&format!("{path}{query}"), &ada.token).await;
            let items = page["items"].as_array().expect("items");
            assert_eq!(
                (items.len(), &page["total"]),
                (expected, &json!(total)),
                "{path}{query}"
            );
        }
    }
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn exports_are_safe_and_reproducible(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let ada = server.person("Ada").await;
    let group = server.group(&ada, "Flat", &[]).await;
    let members = format!("/groups/{group}/members");
    for name in ["Zed", "=1+1", "Max"] {
        server
            .post(&members, &ada.token, json!({ "name": name }))
            .await;
    }
    let people = server.get(&format!("/groups/{group}"), &ada.token).await;
    let people = people["data"]["members"]
        .as_array()
        .expect("members")
        .clone();
    let evil = people
        .iter()
        .find(|member| member.to_string().contains("=1+1"))
        .expect("member");
    let evil = text(evil.pointer("/user/id").unwrap_or(&evil["id"]));
    server.expense(&group, 200, &ada, &[&ada.id, &evil]).await;

    let path = format!("/groups/{group}/export");
    let first = server
        .call(Method::GET, &path, &ada.token, Value::Null)
        .await;
    assert_eq!(first.status, 200);
    assert!(first.header("content-type").starts_with("text/csv"));
    assert!(
        first
            .header("content-disposition")
            .starts_with("attachment")
    );
    let file = first.text();
    let rows: Vec<Vec<&str>> = file.lines().map(|line| line.split(',').collect()).collect();
    assert_eq!(rows.len(), 2, "{file}");
    let column = rows[0]
        .iter()
        .position(|name| *name == "'=1+1")
        .expect("column");
    assert_eq!(rows[1][column], "-1.00");
    let again = server
        .call(Method::GET, &path, &ada.token, Value::Null)
        .await;
    assert_eq!(again.bytes, first.bytes);
    Ok(())
}
