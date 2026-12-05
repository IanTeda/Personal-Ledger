//! # Push/Pull Sync Demo (FC-SYNC-003)
//!
//! Proves the Sync Server's basic push/pull mechanism end-to-end, through real gRPC
//! calls over a real socket and real SQLite files -- not mocks -- mirroring how
//! [Scaffold bin-sync-server](https://github.com/IanTeda/Personal-Ledger/issues/41)
//! was verified with `grpcurl`.
//!
//! Two independent local SQLite Clients ("A" and "B") each hold their own full copy of
//! the `categories` table, the same "Client holds its own local Ledger copy" pattern
//! `bin-desktop`'s embedded-SQLite demo established. Client A makes local edits and
//! pushes them as Change Sets while Client B is offline; Client B then connects for the
//! first time and pulls everything queued in one batch -- proving offline catch-up, not
//! just online-online sync -- and applies the Change Sets to its own local table.
//! Finally, the Sync Server's Change Set log is reopened from a fresh connection to
//! prove it is a durable store, not in-memory state (ADR-0009).
//!
//! Scoped to this ticket's Non-goals: Change Set construction/application here is a
//! demo-only helper limited to the `categories` table's known columns, not a generic
//! change-data-capture or arbitrary-table sync engine.
//!
//! `SyncService` sits behind the auth interceptor (#50, ADR-0010) -- this test mints
//! an access token directly via `bin_sync_server::auth::jwt::issue_access_token`
//! rather than driving the full HTTP OAuth2/PKCE dance (that's `tests/auth_flow.rs`'s
//! job); this test's actual subject is push/pull, not auth.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration test crate: a failed setup should fail the test"
)]

use std::sync::Arc;

use bin_sync_server::auth;
use bin_sync_server::sync::{self, SyncService};
use lib_core::{HlcClock, RowID};
use lib_database::{ChangeSet, DatabaseConnection};
use lib_rpc::{
    PullRequest, PushRequest, SyncServiceClient, SyncServiceServer, UtilitiesService,
    UtilitiesServiceServer,
};
use secrecy::SecretString;
use sqlx::SqlitePool;
use tonic::transport::Server;

/// The instant every Clock in this test reads: fixed, so no part of the test reads the real
/// time, and after it, since the auth interceptor's access-token expiry check still reads the
/// real time through `jsonwebtoken`.
fn test_now() -> lib_core::Timestamp {
    lib_core::Timestamp::at(
        lib_core::Date::ymd(2100, 1, 1),
        lib_core::TimeOfDay::MIDNIGHT,
    )
}

/// A Clock that always reads [`test_now`], in UTC.
fn test_clock() -> lib_core::Clock {
    lib_core::Clock::east_of_utc(test_now, 0)
}

/// Start the Sync Server (both `SyncService` and `UtilitiesService`, matching
/// `main.rs`) bound to an OS-assigned ephemeral port, backed by a fresh SQLite file at
/// `db_path`. `SyncService` is behind the same auth interceptor `main.rs` wires up.
/// Returns the bound address and the JWT signing key (so the test can mint its own
/// access tokens); the server runs in a background task for the test's lifetime.
async fn spawn_sync_server(db_path: &std::path::Path) -> (std::net::SocketAddr, SecretString) {
    let connection = DatabaseConnection::new(format!("sqlite://{}?mode=rwc", db_path.display()))
        .await
        .expect("Sync Server database connection should establish");
    let pool = connection.into_pool();
    sqlx::migrate!("../../libs/lib-database/migrations/sync-server")
        .run(&pool)
        .await
        .expect("Sync Server migrations should apply");

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("should bind an ephemeral port");
    let addr = listener
        .local_addr()
        .expect("bound listener has a local address");
    let incoming = tokio_stream::wrappers::TcpListenerStream::new(listener);

    let signing_key_material = "test-only-signing-key-not-for-production".to_string();
    let interceptor_key = SecretString::from(signing_key_material.clone());
    let test_key = SecretString::from(signing_key_material);

    let sync_service = SyncServiceServer::with_interceptor(
        SyncService::new(Arc::new(pool), test_clock()),
        auth::interceptor::AuthInterceptor::new(interceptor_key),
    );
    tokio::spawn(async move {
        Server::builder()
            .add_service(UtilitiesServiceServer::new(UtilitiesService::default()))
            .add_service(sync_service)
            .serve_with_incoming(incoming)
            .await
            .expect("Sync Server should serve without error");
    });

    (addr, test_key)
}

/// Attach a bearer access token to an outgoing gRPC request.
fn bearer_request<T>(message: T, access_token: &str) -> tonic::Request<T> {
    let mut request = tonic::Request::new(message);
    let value = format!("Bearer {access_token}")
        .parse()
        .expect("bearer header value should be valid ASCII");
    request.metadata_mut().insert("authorization", value);
    request
}

/// Set up a Client's own local SQLite Ledger copy -- migrated with `lib-database`'s
/// full schema, same as `bin-desktop`'s embedded-SQLite demo.
async fn client_pool(db_path: &std::path::Path) -> SqlitePool {
    let connection = DatabaseConnection::new(format!("sqlite://{}?mode=rwc", db_path.display()))
        .await
        .expect("Client database connection should establish");
    let pool = connection.into_pool();
    sqlx::migrate!("../../libs/lib-database/migrations/client")
        .run(&pool)
        .await
        .expect("Client migrations should apply");
    pool
}

/// Decompose a demo Category row into its field-level Change Sets -- the demo-only stand-in
/// for a future Client write-path's change capture (out of scope here; see the ticket's
/// Non-goals). Every field is stringified explicitly rather than attempting a generic
/// to-string conversion, since the receiving side's `apply_category_field_change` must
/// parse each one back with the matching logic.
fn categories_row_to_change_sets(
    category: &DemoCategory,
    client_id: RowID,
    clock: &mut HlcClock,
) -> Vec<ChangeSet> {
    let fields: Vec<(&str, Option<String>)> = vec![
        ("name", Some(category.name.clone())),
        (
            "category_type",
            Some(category.category_type.as_str().to_string()),
        ),
    ];

    fields
        .into_iter()
        .map(|(field_name, value)| {
            lib_database::change_sets::ChangeSetBuilder::new()
                .with_id(RowID::new())
                .with_table_name("categories")
                .with_row_id(category.id)
                .with_field_name(field_name)
                .with_value_opt(value)
                .with_hlc(clock.tick())
                .with_client_id(client_id)
                .with_created_on_opt(Some(test_now()))
                .build()
                .expect("demo Change Set should always build")
        })
        .collect()
}

/// Apply a pulled Change Set to a Client's local `categories` table. Allowlisted to
/// `categories`' known columns only -- not a generic arbitrary-table sync engine (see
/// the ticket's Non-goals) -- using runtime-bound queries (not `sqlx::query!`) so this
/// test crate doesn't need its own `.sqlx` offline cache.
async fn apply_category_field_change(
    pool: &SqlitePool,
    row_id: RowID,
    field_name: &str,
    value: Option<&str>,
) {
    let row_id_str = row_id.to_string();

    // Materialise a placeholder row on first sight of this row_id, satisfying the
    // `categories` table's NOT NULL constraints (the row_id itself as the name) -- the same
    // problem a real Client applying a brand-new row's
    // Change Sets one field at a time would need to solve.
    sqlx::query(
        r#"
            INSERT INTO categories (id, name, category_type)
            VALUES (?, ?, 'expense')
            ON CONFLICT(id) DO NOTHING
        "#,
    )
    .bind(&row_id_str)
    .bind(&row_id_str)
    .execute(pool)
    .await
    .expect("placeholder row insert should succeed");

    let column = match field_name {
        "name" | "category_type" => field_name,
        other => panic!(
            "apply_category_field_change: unsupported field '{other}' -- this demo is scoped to categories' known columns"
        ),
    };

    let sql = format!("UPDATE categories SET {column} = ? WHERE id = ?");
    sqlx::query(&sql)
        .bind(value)
        .bind(&row_id_str)
        .execute(pool)
        .await
        .expect("field update should succeed");
}

/// The demo's Category row: the `categories` columns it syncs, `name` and `category_type`, on a
/// top-level row. `lib-database`'s Categories adapter takes `lib-categories`' ids and writes
/// through the shared writer (#858), so the demo reads and writes its rows itself, with
/// runtime-bound queries so this test crate needs no `.sqlx` offline cache.
#[derive(Debug, Clone, PartialEq)]
struct DemoCategory {
    id: RowID,
    name: String,
    category_type: lib_core::CategoryTypes,
}

impl DemoCategory {
    async fn insert(&self, pool: &SqlitePool) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO categories (id, name, category_type) VALUES (?, ?, ?)")
            .bind(self.id)
            .bind(&self.name)
            .bind(self.category_type.as_str())
            .execute(pool)
            .await?;
        Ok(())
    }

    async fn find_by_id(id: RowID, pool: &SqlitePool) -> Result<Option<Self>, sqlx::Error> {
        let row: Option<(String, String)> =
            sqlx::query_as("SELECT name, category_type FROM categories WHERE id = ?")
                .bind(id)
                .fetch_optional(pool)
                .await?;
        Ok(row.map(|(name, category_type)| Self {
            id,
            name,
            category_type: category_type
                .parse()
                .expect("the table's check allows only a known type"),
        }))
    }
}

fn new_demo_category(name: &str) -> DemoCategory {
    DemoCategory {
        id: RowID::new(),
        name: name.to_string(),
        category_type: lib_core::CategoryTypes::Expense,
    }
}

#[tokio::test]
async fn push_pull_sync_with_offline_catch_up() {
    let temp_dir = tempfile::tempdir().expect("should create a scratch tempdir");
    let (server_addr, signing_key) =
        spawn_sync_server(&temp_dir.path().join("sync-server.db")).await;
    let client_a_pool = client_pool(&temp_dir.path().join("client-a.db")).await;
    let client_b_pool = client_pool(&temp_dir.path().join("client-b.db")).await;

    let mut client = SyncServiceClient::connect(format!("http://{server_addr}"))
        .await
        .expect("should connect to the running Sync Server");

    // Any valid, signed access token authorises calls -- this test's subject is
    // push/pull, not who's allowed to call it (see tests/auth_flow.rs for that).
    let access_token = auth::jwt::issue_access_token(RowID::new(), &signing_key, test_now())
        .expect("should be able to issue a test access token");

    let client_a_id = RowID::new();
    let mut client_a_clock = HlcClock::new(test_clock());

    // -- Client A: create a category locally, and push its Change Sets --
    let category_one = new_demo_category("Groceries");
    category_one.insert(&client_a_pool).await.unwrap();

    let change_sets_one =
        categories_row_to_change_sets(&category_one, client_a_id, &mut client_a_clock);
    let push_response = client
        .push(bearer_request(
            PushRequest {
                change_sets: change_sets_one
                    .iter()
                    .cloned()
                    .map(sync::to_proto)
                    .collect(),
            },
            &access_token,
        ))
        .await
        .expect("first push should succeed")
        .into_inner();
    assert_eq!(push_response.accepted_count as usize, change_sets_one.len());

    // -- Offline catch-up: Client A creates a second category and pushes more Change
    // Sets while Client B does nothing -- simulating changes queued while B was down --
    let category_two = new_demo_category("Rent");
    category_two.insert(&client_a_pool).await.unwrap();

    let change_sets_two =
        categories_row_to_change_sets(&category_two, client_a_id, &mut client_a_clock);
    client
        .push(bearer_request(
            PushRequest {
                change_sets: change_sets_two
                    .iter()
                    .cloned()
                    .map(sync::to_proto)
                    .collect(),
            },
            &access_token,
        ))
        .await
        .expect("second push should succeed");

    // -- Client B connects for the first time and pulls everything in one call --
    let pull_response = client
        .pull(bearer_request(
            PullRequest {
                since_id: None,
                limit: 100,
            },
            &access_token,
        ))
        .await
        .expect("pull should succeed")
        .into_inner();

    let expected_change_set_count = change_sets_one.len() + change_sets_two.len();
    assert_eq!(
        pull_response.change_sets.len(),
        expected_change_set_count,
        "Client B should catch up on every Change Set queued while it was offline, in one batch"
    );

    // -- Client B applies every pulled Change Set to its own local table --
    for change_set in &pull_response.change_sets {
        let row_id: RowID = change_set.row_id.parse().unwrap();
        apply_category_field_change(
            &client_b_pool,
            row_id,
            &change_set.field_name,
            change_set.value.as_deref(),
        )
        .await;
    }

    // -- Assert: Client B now has both categories, matching Client A's field values --
    let synced_one = DemoCategory::find_by_id(category_one.id, &client_b_pool)
        .await
        .unwrap()
        .expect("category one should have synced to Client B");
    assert_eq!(synced_one, category_one);

    let synced_two = DemoCategory::find_by_id(category_two.id, &client_b_pool)
        .await
        .unwrap()
        .expect("category two should have synced to Client B");
    assert_eq!(synced_two, category_two);

    // -- Durability: reopen the Sync Server's Change Set log from a fresh connection
    // (not the still-running server's own pool) and confirm the log survived --
    // proving it's a durable store, not in-memory state (ADR-0009) --
    let reopened = DatabaseConnection::new(format!(
        "sqlite://{}?mode=rwc",
        temp_dir.path().join("sync-server.db").display()
    ))
    .await
    .expect("should reopen the Sync Server's database file");
    let durable_change_sets = ChangeSet::find_since(None, 100, reopened.pool())
        .await
        .unwrap();
    assert_eq!(durable_change_sets.len(), expected_change_set_count);
}

#[tokio::test]
async fn a_pushed_change_set_is_stamped_with_the_service_clocks_instant() {
    let temp_dir = tempfile::tempdir().expect("should create a scratch tempdir");
    let server_db = temp_dir.path().join("sync-server.db");
    let (server_addr, signing_key) = spawn_sync_server(&server_db).await;
    let mut client = SyncServiceClient::connect(format!("http://{server_addr}"))
        .await
        .expect("should connect to the running Sync Server");
    let access_token = auth::jwt::issue_access_token(RowID::new(), &signing_key, test_now())
        .expect("should be able to issue a test access token");

    // The Client stamps its own copy a day earlier, so only the server's stamp can match.
    let client_stamp = test_now() - std::time::Duration::from_secs(24 * 60 * 60);
    let mut change_set = categories_row_to_change_sets(
        &new_demo_category("Groceries"),
        RowID::new(),
        &mut HlcClock::new(test_clock()),
    )
    .remove(0);
    change_set.created_on = client_stamp;
    client
        .push(bearer_request(
            PushRequest {
                change_sets: vec![sync::to_proto(change_set.clone())],
            },
            &access_token,
        ))
        .await
        .expect("push should succeed");

    let reopened = DatabaseConnection::new(format!("sqlite://{}?mode=rwc", server_db.display()))
        .await
        .expect("should reopen the Sync Server's database file");
    let stored = ChangeSet::find_since(None, 100, reopened.pool())
        .await
        .unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].id, change_set.id);
    assert_eq!(stored[0].created_on, test_now());
}
