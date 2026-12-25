use axum::body::Body;
use axum::http::header::AUTHORIZATION;
use axum::http::{Method, Request};
use rsauth::vault::{Envelope, Group, GroupState, Identity, Keys, OsRandom, Seat, Trust, new_id};
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::support::{Person, Reply, Server, TestResult, V1, expense, text};

const LABEL: &str = "test/record/v1";

/// Someone's device, with their key.
struct Device {
    person: Person,
    account: String,
    keys: Keys,
    identity: Identity,
    trust: Trust,
}

impl Device {
    /// Makes the vault and the sharing key, as a device does before it encrypts anything.
    async fn new(server: &Server, name: &str) -> Self {
        let person = server.person(name).await;
        let me = server.get("/me", &person.token).await;
        let account = text(&me["data"]["accountId"]);
        let keys = Keys::generate(&mut OsRandom);
        let slot = keys
            .passphrase(
                &mut OsRandom,
                &new_id(&mut OsRandom),
                "Passphrase",
                "correct horse battery staple",
            )
            .expect("slot");
        let vault = keys.create(vec![slot], 1).expect("vault");
        let vault = serde_json::to_value(vault).expect("json");
        let made = server
            .at(Method::POST, "/api/auth/vault", &person.token, vault)
            .await;
        assert!(made.status.is_success(), "{}", made.text());
        let identity = Identity::generate(&mut OsRandom, &account).expect("identity");
        let trust = Trust::new();
        let sharing = identity
            .save(&mut OsRandom, &keys, &trust, 0)
            .expect("sharing");
        let sharing = serde_json::to_value(sharing).expect("json");
        let saved = server
            .at(Method::PUT, "/api/auth/sharing", &person.token, sharing)
            .await;
        assert!(saved.status.is_success(), "{}", saved.text());
        // The first look opens their own space.
        let spaces = server.get("/sealed", &person.token).await;
        assert_eq!(spaces["items"][0]["id"], json!(account));
        Self {
            person,
            account,
            keys,
            identity,
            trust,
        }
    }

    fn seat(&self, is_manager: bool) -> Seat {
        Seat {
            account: self.account.clone(),
            key: self.identity.public(),
            manager: is_manager,
        }
    }

    async fn encrypt(&self, server: &Server) {
        let status = server.get("/encryption", &self.person.token).await;
        let state = json!({ "state": status["data"]["state"] });
        let on = server
            .call(Method::POST, "/encryption/on", &self.person.token, state)
            .await;
        assert_eq!(on.status, 204, "{}", on.text());
    }

    /// Makes a group with only this account in it, and its space.
    async fn group(&mut self, server: &Server) -> (String, Group) {
        let id = new_id(&mut OsRandom);
        let seats = [self.seat(true)];
        let (group, change) = self
            .identity
            .create_group(&mut OsRandom, &self.keys, &mut self.trust, &id, &seats)
            .expect("group");
        let change = serde_json::to_value(change).expect("json");
        let token = &self.person.token;
        let made = server
            .at(Method::POST, "/api/auth/sharing/groups", token, change)
            .await;
        assert!(made.status.is_success(), "{}", made.text());
        server.post("/sealed", token, json!({ "id": id })).await;
        (id, group)
    }

    async fn change(&mut self, server: &Server, id: &str, group: &Group, seats: &[Seat]) -> Group {
        let (group, change) = group
            .change(
                &mut OsRandom,
                &self.identity,
                &self.keys,
                &mut self.trust,
                seats,
                false,
            )
            .expect("change");
        let change = serde_json::to_value(change).expect("json");
        let path = format!("/api/auth/sharing/groups/{id}");
        let changed = server
            .at(Method::PUT, &path, &self.person.token, change)
            .await;
        assert!(changed.status.is_success(), "{}", changed.text());
        group
    }

    async fn write(&self, server: &Server, space: &str, records: Value) -> Reply {
        let path = format!("/sealed/{space}/records");
        let body = json!({ "records": records });
        server
            .call(Method::POST, &path, &self.person.token, body)
            .await
    }
}

fn seal(keys: &Keys, id: &str, version: i64, value: &Value) -> Value {
    let envelope = keys
        .seal_value(&mut OsRandom, LABEL, "record", id, value)
        .expect("sealed");
    json!({ "id": id, "version": version, "kid": envelope.kid, "sealed": envelope.sealed })
}

fn open(keys: &Keys, record: &Value) -> Value {
    let envelope = Envelope {
        kid: text(&record["kid"]),
        sealed: text(&record["sealed"]),
    };
    keys.open_value(LABEL, "record", &text(&record["id"]), &envelope)
        .expect("opened")
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn an_encrypted_account_leaves_nothing_readable(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let ada = Device::new(&server, "Ada").await;
    let token = &ada.person.token;
    let old = server.get("/encryption", token).await;
    assert_eq!(old["data"]["encrypted"], false);
    let group = server.group(&ada.person, "Flat", &[]).await;
    server
        .expense(&group, 900, &ada.person, &[&ada.person.id])
        .await;

    server
        .refuses(
            token,
            (409, "CONFLICT"),
            vec![(
                Method::POST,
                "/encryption/on".to_owned(),
                json!({ "state": old["data"]["state"] }),
            )],
        )
        .await;
    server
        .refuses(
            token,
            (422, "ENCRYPTION_OFF"),
            vec![(
                Method::POST,
                "/encryption/off".to_owned(),
                json!({ "meId": ada.person.id, "people": [] }),
            )],
        )
        .await;

    let id = new_id(&mut OsRandom);
    let dinner = json!({ "description": "Dinner" });
    let record = seal(&ada.keys, &id, 0, &dinner);
    let saved = ada.write(&server, &ada.account, json!([record])).await;
    assert_eq!(saved.json(200)["data"]["saved"][0]["version"], 1);
    ada.encrypt(&server).await;

    for table in [
        "expenses",
        "expense_shares",
        "groups",
        "group_members",
        "activities",
    ] {
        let left: i64 =
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
                .fetch_one(&server.pool)
                .await?;
        assert_eq!(left, 0, "{table}");
    }
    assert_eq!(server.get("/me", token).await["data"]["encrypted"], true);
    let paid = expense(None, 900, &ada.person.id, &[&ada.person.id]);
    server
        .refuses(
            token,
            (422, "ENCRYPTION_ON"),
            vec![
                (Method::GET, "/groups".to_owned(), Value::Null),
                (Method::GET, "/activity".to_owned(), Value::Null),
                (Method::POST, "/expenses".to_owned(), paid),
            ],
        )
        .await;
    let page = server
        .get(&format!("/sealed/{}/records", ada.account), token)
        .await;
    assert_eq!(open(&ada.keys, &page["data"]["records"][0]), dinner);

    let trip = new_id(&mut OsRandom);
    let lunch = new_id(&mut OsRandom);
    let mut paid = expense(Some(&trip), 900, &ada.person.id, &[&ada.person.id]);
    paid["id"] = json!(lunch);
    let bundle = json!({
        "meId": ada.person.id,
        "people": [],
        "groups": [{ "id": trip, "name": "Trip", "memberIds": [ada.person.id] }],
        "expenses": [paid],
        "comments": [{
            "id": new_id(&mut OsRandom),
            "expenseId": lunch,
            "userId": ada.person.id,
            "body": "Great soup",
            "createdAt": "2026-01-02T03:04:05Z",
        }],
    });
    server
        .call(Method::POST, "/encryption/off", token, bundle)
        .await
        .json(200);
    let groups = server.get("/groups", token).await;
    assert_eq!(groups["items"][0]["name"], "Trip");
    let comments = server
        .get(&format!("/expenses/{lunch}/comments"), token)
        .await;
    assert_eq!(comments["items"][0]["body"], "Great soup");
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM sealed_records")
        .fetch_one(&server.pool)
        .await?;
    assert_eq!(left, 0);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn whoever_shares_readable_expenses_cannot_encrypt(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let ada = Device::new(&server, "Ada").await;
    let ben = server.person("Ben").await;
    server.group(&ada.person, "Flat", &["Ben"]).await;
    let status = server.get("/encryption", &ada.person.token).await;
    let state = json!({ "state": status["data"]["state"] });
    assert_eq!(status["data"]["blockers"][0]["id"], json!(ben.id));
    server
        .refuses(
            &ada.person.token,
            (422, "ENCRYPTION_SHARED"),
            vec![(Method::POST, "/encryption/on".to_owned(), state)],
        )
        .await;
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn a_group_is_read_only_with_its_key(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let mut ada = Device::new(&server, "Ada").await;
    let mut ben = Device::new(&server, "Ben").await;
    ada.encrypt(&server).await;
    ben.encrypt(&server).await;
    let (space, group) = ada.group(&server).await;
    let id = new_id(&mut OsRandom);
    let name = json!({ "name": "Trip" });
    let record = seal(group.keys(), &id, 0, &name);
    ada.write(&server, &space, json!([record])).await.json(200);

    // Asking to join gives no access.
    let records = format!("/sealed/{space}/records");
    let invites = format!("/sealed/{space}/invites");
    let link = server.post(&invites, &ada.person.token, Value::Null).await;
    let token = json!({ "token": link["data"]["token"] });
    let joined = server
        .call(Method::POST, "/sealed/join", &ben.person.token, token)
        .await
        .json(200);
    assert_eq!(joined["data"]["inviterId"], json!(ada.account));
    let get = |path: &str| (Method::GET, path.to_owned(), Value::Null);
    let not_found = (404, "ENTITY_NOT_FOUND");
    let asked = vec![get(&records)];
    server.refuses(&ben.person.token, not_found, asked).await;
    let members = format!("/sealed/{space}/members");
    let waiting = server.get(&members, &ada.person.token).await;
    assert_eq!(waiting["total"], 2);

    // A manager hands over the key.
    let trusted = ben.identity.public();
    ada.trust.accept(&ben.account, &trusted, true)?;
    let seats = [ada.seat(true), ben.seat(false)];
    let group = ada.change(&server, &space, &group, &seats).await;
    ben.trust
        .accept(&ada.account, &ada.identity.public(), true)?;
    let path = format!("/api/auth/sharing/groups/{space}");
    let state = server
        .at(Method::GET, &path, &ben.person.token, Value::Null)
        .await
        .json(200);
    let state: GroupState = serde_json::from_value(state["data"].clone())?;
    let opened = ben.identity.open_group(&mut ben.trust, &space, &state)?;

    // An invitation gives no access before it is accepted.
    server
        .refuses(&ben.person.token, not_found, vec![get(&records)])
        .await;
    let accept = format!("{path}/accept");
    let accepted = server
        .at(Method::POST, &accept, &ben.person.token, Value::Null)
        .await;
    assert_eq!(accepted.status, 204, "{}", accepted.text());
    let page = server.get(&records, &ben.person.token).await;
    assert_eq!(open(opened.keys(), &page["data"]["records"][0]), name);

    // Two changes to one version: the second comes back.
    let first = seal(opened.keys(), &id, 1, &json!({ "name": "Ben's" }));
    ben.write(&server, &space, json!([first])).await.json(200);
    let second = seal(group.keys(), &id, 1, &json!({ "name": "Ada's" }));
    let late = ada.write(&server, &space, json!([second])).await.json(200);
    assert_eq!(late["data"]["saved"], json!([]));
    let current = &late["data"]["conflicts"][0];
    assert_eq!(open(group.keys(), current)["name"], "Ben's");
    assert_eq!(current["author"], json!(ben.account));

    // Whoever is removed reads nothing more, and their key is not taken any longer.
    let seats = [ada.seat(true)];
    let group = ada.change(&server, &space, &group, &seats).await;
    server
        .refuses(&ben.person.token, not_found, vec![get(&records)])
        .await;
    let old = seal(opened.keys(), &id, 2, &name);
    let refused = ada.write(&server, &space, json!([old])).await.json(422);
    assert_eq!(refused["code"], "ENCRYPTION_KEY_REPLACED");
    let new = seal(group.keys(), &id, 2, &name);
    ada.write(&server, &space, json!([new])).await.json(200);
    let gone = format!("{members}/{}", ben.account);
    let removed = server
        .call(Method::DELETE, &gone, &ada.person.token, Value::Null)
        .await;
    assert_eq!(removed.status, 204, "{}", removed.text());
    let spaces = server.get("/sealed", &ben.person.token).await;
    assert_eq!(spaces["total"], 1);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn files_stay_with_their_space(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let ada = Device::new(&server, "Ada").await;
    let ben = Device::new(&server, "Ben").await;
    let id = new_id(&mut OsRandom);
    let kid = ada.keys.kid().to_string();
    let large = vec![7; 3 << 20];
    let put = |kid: &str| {
        let path = format!("{V1}/sealed/{}/files/{id}?kid={kid}", ada.account);
        Request::put(path)
            .header(AUTHORIZATION, format!("Bearer {}", ada.person.token))
            .body(Body::from(large.clone()))
            .expect("request")
    };
    let refused = server.send(put("other")).await.json(422);
    assert_eq!(refused["code"], "ENCRYPTION_KEY_REPLACED");
    assert_eq!(server.send(put(&kid)).await.status, 204);

    let path = format!("/sealed/{}/files/{id}", ada.account);
    let file = server
        .call(Method::GET, &path, &ada.person.token, Value::Null)
        .await;
    assert_eq!(file.bytes, large);
    let asked = vec![(Method::GET, path.clone(), Value::Null)];
    server
        .refuses(&ben.person.token, (404, "ENTITY_NOT_FOUND"), asked.clone())
        .await;
    let deleted = server
        .call(Method::DELETE, &path, &ada.person.token, Value::Null)
        .await;
    assert_eq!(deleted.status, 204);
    server
        .refuses(&ada.person.token, (404, "ENTITY_NOT_FOUND"), asked)
        .await;
    Ok(())
}
