//! Calls as the app makes them, with the server's part played by the test.

use fairshare_vault::{Reply, call};
use serde_json::{Value, json};

const ADA: &str = "0b51c1ba-9f6c-4f0b-8f43-5a6f5d2f3a01";
const BEN: &str = "0b51c1ba-9f6c-4f0b-8f43-5a6f5d2f3a02";
const RECORD: &str = "0b51c1ba-9f6c-4f0b-8f43-5a6f5d2f3a03";
const PASSPHRASE: &str = "correct horse battery";

fn ask(name: &str, input: Value) -> Value {
    let request = json!({ "name": name, "input": input }).to_string();
    let Reply { json, .. } = call(request.as_bytes(), &[]);
    serde_json::from_slice(&json).expect("json")
}

fn ok(name: &str, input: Value) -> Value {
    let answer = ask(name, input);
    assert!(answer.get("error").is_none(), "{name}: {answer}");
    answer["ok"].clone()
}

fn refused(name: &str, input: Value) -> String {
    let answer = ask(name, input);
    answer["error"]["name"].as_str().expect("error").to_owned()
}

/// The vault as the server answers it.
fn header(body: &Value) -> Value {
    let mut header = body.clone();
    header.as_object_mut().expect("object").remove("proof");
    header
}

#[test]
fn a_vault_opens_with_its_secrets_only() {
    let made = ok(
        "createVault",
        json!({ "passphrase": PASSPHRASE, "start": 1 }),
    );
    let vault = header(&made["vault"]);
    let opened = ok(
        "unlock",
        json!({ "header": vault, "passphrase": PASSPHRASE }),
    );
    assert_eq!(opened["keys"], made["keys"]);
    let opened = ok(
        "unlock",
        json!({ "header": vault, "recovery": made["recovery"] }),
    );
    assert_eq!(opened["keys"], made["keys"]);
    let wrong = json!({ "header": vault, "passphrase": "wrong horse battery" });
    assert_eq!(refused("unlock", wrong), "WrongSecret");
    let old = json!({ "header": vault, "passphrase": PASSPHRASE, "seen": 2 });
    assert_eq!(refused("unlock", old), "Rollback");
    let weak = json!({ "passphrase": "short", "start": 1 });
    assert_eq!(refused("createVault", weak), "WeakPassphrase");

    let read = |keys: &Value, header: &Value| json!({ "keys": keys, "seen": 1, "header": header });
    let none = Value::Null;
    assert_eq!(ok("standing", read(&made["keys"], &vault)), "unlocked");
    assert_eq!(ok("standing", read(&none, &vault)), "locked");
    assert_eq!(refused("standing", read(&made["keys"], &none)), "Unproven");

    let end = ok(
        "disableVault",
        json!({ "header": vault, "keys": made["keys"] }),
    );
    let kid = made["keys"].as_str().expect("keys").split('.').next();
    let retired = json!([{ "kid": kid, "seal": end["retiredSeal"], "epoch": 1 }]);
    let mut ended = read(&made["keys"], &none);
    ended["retired"] = retired;
    assert_eq!(refused("standing", ended), "Ended");
}

#[test]
fn records_and_files_open_as_themselves_only() {
    let made = ok(
        "createVault",
        json!({ "passphrase": PASSPHRASE, "start": 1 }),
    );
    let holder = json!({ "keys": made["keys"] });
    let dinner = json!({ "description": "Dinner", "total": 4200 });
    let records = json!([{ "id": RECORD, "value": dinner }]);
    let sealed = ok("seal", json!({ "holder": holder, "records": records }));
    let mut moved = sealed[0].clone();
    moved["id"] = json!(ADA);
    let both = json!({ "holder": holder, "records": [sealed[0], moved] });
    let opened = ok("open", both);
    assert_eq!(opened[0]["value"], dinner);
    assert_eq!(opened[1]["error"]["name"], "Damaged");

    let picture = vec![7; 200_000];
    let input = |kid: &Value| json!({ "holder": holder, "id": RECORD, "kid": kid });
    let request = |name: &str, kid: &Value| {
        json!({ "name": name, "input": input(kid) })
            .to_string()
            .into_bytes()
    };
    let file = call(&request("sealFile", &Value::Null), &picture);
    let head: Value = serde_json::from_slice(&file.json).expect("json");
    let opened = call(&request("openFile", &head["ok"]["kid"]), &file.data);
    assert_eq!(opened.data, picture);
}

#[test]
fn a_group_passes_its_key_on_and_replaces_it() {
    let person = |account: &str| {
        let vault = ok(
            "createVault",
            json!({ "passphrase": PASSPHRASE, "start": 1 }),
        );
        let mut made = ok(
            "createSharing",
            json!({ "account": account, "keys": vault["keys"] }),
        );
        made["keys"] = vault["keys"].clone();
        made
    };
    let (ada, ben) = (person(ADA), person(BEN));
    let made = ok(
        "createGroup",
        json!({ "identity": ada["identity"], "keys": ada["keys"], "trust": ada["trust"] }),
    );
    let id = made["group"]["header"]["group"].clone();
    let holder = json!({ "group": made["group"] });
    let records = json!([{ "id": RECORD, "value": "Trip" }]);
    let old = ok("seal", json!({ "holder": holder, "records": records }));

    let key = |whose: &Value| whose["body"]["publicKey"].clone();
    let seat = |account: &str, whose: &Value, manager: bool| json!({ "account": account, "key": key(whose), "manager": manager });
    let asked = json!({ "account": BEN, "key": key(&ben), "trust": made["trust"] });
    assert_eq!(ok("keyCode", asked)["known"], "new");
    let accept = json!({ "trust": made["trust"], "account": BEN, "key": key(&ben) });
    let trust = ok("acceptKey", accept);
    let seats = json!([seat(ADA, &ada, true), seat(BEN, &ben, false)]);
    let shared = ok(
        "changeGroup",
        json!({ "group": made["group"], "identity": ada["identity"], "keys": ada["keys"], "trust": trust, "seats": seats }),
    );
    let grants = shared["change"]["grants"].as_array().expect("grants");
    let grant = grants.iter().find(|grant| grant["account"] == BEN);
    let change = &shared["change"];
    let state = json!({
        "headers": [{ "header": change["header"], "signature": change["signature"] }],
        "grant": grant.expect("grant")["sealed"],
        "past": [],
        "members": [ADA, BEN],
    });
    let open = |trust: &Value| json!({ "identity": ben["identity"], "trust": trust, "id": id, "state": state });
    assert_eq!(refused("openGroup", open(&ben["trust"])), "Untrusted");
    let accept = json!({ "trust": ben["trust"], "account": ADA, "key": key(&ada) });
    let opened = ok("openGroup", open(&ok("acceptKey", accept)));
    let holder = json!({ "group": opened["group"] });
    let read = ok("open", json!({ "holder": holder, "records": old }));
    assert_eq!(read[0]["value"], "Trip");

    let alone = json!([seat(ADA, &ada, true)]);
    let renewed = ok(
        "changeGroup",
        json!({ "group": shared["group"], "identity": ada["identity"], "keys": ada["keys"], "trust": shared["trust"], "seats": alone }),
    );
    let holder = json!({ "group": renewed["group"] });
    let new = ok("seal", json!({ "holder": holder, "records": records }));
    let read = ok(
        "open",
        json!({ "holder": { "group": opened["group"] }, "records": new }),
    );
    assert_eq!(read[0]["error"]["name"], "OtherKey");
}
