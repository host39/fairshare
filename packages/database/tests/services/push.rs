use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use fairshare_core::domains::push::{
    Device, DeviceInput, MAX_DEVICES, PushSender, PushService, SendError,
};
use fairshare_core::domains::rates::{RateSource, RateTable, RatesService};
use fairshare_core::ports::blobs::BlobStore;
use fairshare_core::{DomainError, DomainResult};
use fairshare_database::{SqlxBlobStore, ensure_vapid_key};
use jiff::SignedDuration;
use sqlx::PgPool;
use uuid::Uuid;

use crate::support::{ALL, NOT_FOUND, TestResult, World, code};

/// What the push service answers next.
#[derive(Clone, Copy)]
enum Answer {
    Works,
    Gone,
    Fails,
}

struct Service(Mutex<Answer>);

#[async_trait]
impl PushSender for Service {
    async fn send(&self, _device: &Device, _payload: &[u8]) -> Result<(), SendError> {
        match *self.0.lock().expect("answer") {
            Answer::Works => Ok(()),
            Answer::Gone => Err(SendError::Gone),
            Answer::Fails => Err(SendError::Failed("busy".into())),
        }
    }

    fn public_key(&self) -> &str {
        "key"
    }
}

fn device(endpoint: &str, key: char) -> DeviceInput {
    // `BA` is a first byte of 4, the mark of an uncompressed point.
    let point = format!("BA{}", key.to_string().repeat(85));
    DeviceInput {
        endpoint: format!("https://push.example.com/{endpoint}"),
        p256dh: point,
        auth: "A".repeat(22),
        ..DeviceInput::default()
    }
}

impl World {
    async fn session(&self, person: Uuid) -> Uuid {
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO auth.sessions (created_at, last_used_at, expires_at, id, user_id,
               token_hash, assurance, methods)
             SELECT now(), now(), now() + interval '1 day', $1, account_id, $2, 'aal1', '{email}'
             FROM people WHERE id = $3",
        )
        .bind(id)
        .bind(&id.as_bytes()[..])
        .bind(person)
        .execute(&self.pool)
        .await
        .expect("session");
        id
    }
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn devices_live_as_long_as_their_session(pool: PgPool) -> TestResult {
    let world = World::new(pool).await;
    let ada = world.sign_in("Ada").await;
    let ben = world.sign_in("Ben").await;
    let service = Arc::new(Service(Mutex::new(Answer::Works)));
    let push = PushService::new(world.runtime.clone(), Some(service.clone()), false);
    let answer = |answer| *service.0.lock().expect("answer") = answer;
    let session = world.session(ada).await;

    let (phone, is_new) = push.register(ada, session, &device("phone", 'A')).await?;
    assert!(is_new);
    answer(Answer::Fails);
    push.test(ada).await?;
    let (again, is_new) = push.register(ada, session, &device("phone", 'A')).await?;
    assert_eq!((again.id, again.failures, is_new), (phone.id, 1, false));
    let (again, _) = push.register(ada, session, &device("phone", 'E')).await?;
    assert_eq!(again.failures, 0, "new keys");
    answer(Answer::Works);
    assert_eq!(push.test(ada).await?.sent, 1);
    assert!(
        push.list(ada, ALL).await?.items[0]
            .last_success_at
            .is_some()
    );

    // The phone changes hands.
    let theirs = world.session(ben).await;
    push.register(ben, theirs, &device("phone", 'I')).await?;
    assert_eq!(push.list(ada, ALL).await?.total, 0);
    assert_eq!(code(&push.remove(ada, phone.id).await), NOT_FOUND);
    sqlx::query("DELETE FROM auth.sessions WHERE id = $1")
        .bind(theirs)
        .execute(&world.pool)
        .await?;
    assert_eq!(push.list(ben, ALL).await?.total, 0);
    let late = push.register(ben, theirs, &device("late", 'A')).await;
    assert_ne!(code(&late), "ok", "the session ended");

    push.register(ada, session, &device("tablet", 'A')).await?;
    answer(Answer::Gone);
    assert_eq!(push.test(ada).await?.removed, 1);
    push.register(ada, session, &device("laptop", 'A')).await?;
    answer(Answer::Fails);
    for _ in 0..25 {
        push.test(ada).await?;
    }
    assert_eq!(push.list(ada, ALL).await?.total, 0, "given up on");
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn devices_are_capped(pool: PgPool) -> TestResult {
    let world = World::new(pool).await;
    let ada = world.sign_in("Ada").await;
    let session = world.session(ada).await;
    let service = Arc::new(Service(Mutex::new(Answer::Works)));
    let push = PushService::new(world.runtime.clone(), Some(service), false);
    let inputs: Vec<_> = (0..MAX_DEVICES + 5)
        .map(|index| device(&index.to_string(), 'A'))
        .collect();
    let saved = inputs
        .iter()
        .map(|input| push.register(ada, session, input));
    let saved = futures_util::future::join_all(saved).await;
    assert_eq!(
        saved.iter().filter(|saved| saved.is_ok()).count(),
        MAX_DEVICES
    );
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn servers_share_one_key(pool: PgPool) -> TestResult {
    let world = World::new(pool).await;
    let (first, second) = tokio::join!(
        ensure_vapid_key(&world.pool, b"one"),
        ensure_vapid_key(&world.pool, b"two")
    );
    assert_eq!(first?, second?);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn blobs_come_back_as_they_were(pool: PgPool) -> TestResult {
    let world = World::new(pool).await;
    let blobs = SqlxBlobStore::new(world.pool.clone());
    assert_eq!(blobs.get("a").await?, None);
    blobs.put("a", vec![1, 0, 255], "image/png").await?;
    blobs.put("a", vec![2], "image/png").await?;
    assert_eq!(blobs.get("a").await?, Some(vec![2]));
    blobs.delete("a").await?;
    blobs.delete("a").await?;
    assert_eq!(blobs.get("a").await?, None);
    Ok(())
}

/// Counts how often it is asked, and works only the first time.
#[derive(Default)]
struct Bank(Mutex<usize>);

#[async_trait]
impl RateSource for Bank {
    async fn fetch(&self) -> DomainResult<RateTable> {
        let mut asked = self.0.lock().expect("count");
        *asked += 1;
        let time = "2026-03-15T11:00:00Z".parse().expect("time");
        RateTable::new(
            "USD",
            [("EUR", "0.90"), ("JPY", "150.123456")],
            Some(time),
            time,
        )
        .filter(|_| *asked == 1)
        .ok_or_else(|| DomainError::internal("test.bank.closed", "closed"))
    }
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn rates_outlive_their_source(pool: PgPool) -> TestResult {
    let world = World::new(pool).await;
    let bank = Arc::new(Bank::default());
    let rates = RatesService::new(world.runtime.clone(), Some(bank.clone()));
    rates.refresh().await?;
    let table = rates.latest().await?.expect("rates");
    assert_eq!(table.convert(1000, "USD", "EUR"), Some(900));
    rates.refresh().await?;
    assert_eq!(*bank.0.lock().expect("count"), 1, "fresh rates are kept");
    world.clock.advance(SignedDuration::from_hours(48));
    assert!(rates.refresh().await.is_err());
    assert_eq!(rates.latest().await?, Some(table), "old ones beat none");
    Ok(())
}
