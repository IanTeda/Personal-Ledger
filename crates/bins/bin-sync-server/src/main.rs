use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use clap::Parser;
use rand::RngCore;
use secrecy::SecretString;
use tonic::service::Routes;

use bin_sync_server::{Result, auth, sync};
use lib_config as config;
use lib_rpc::{SyncServiceServer, UtilitiesService, UtilitiesServiceServer};
use lib_tracing as telemetry;
use sync::SyncService;

/// Bootstrap account credentials for this feasibility cycle -- ADR-0010 fixes the
/// Sync Server's user store at exactly one account; real credential provisioning is
/// deliberately deferred as out of scope for this cycle.
const BOOTSTRAP_USERNAME: &str = "admin";
const BOOTSTRAP_PASSWORD: &str = "change-me";

/// Personal Ledger Sync Server.
#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    config: config::ConfigArgs,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    // The Sync Server's one Clock. Its auth and the HLC still read the real time themselves until
    // they are handed it (slice 2 of #1669).
    #[expect(
        clippy::disallowed_methods,
        reason = "the Sync Server's composition root builds its one Clock (ADR-0066)"
    )]
    let clock = lib_core::Clock::system();
    // `parse_for_sync_server`, not `parse` -- ADR-0014's reduced defaults -> explicit path ->
    // env chain, skipping the Client-only system/user/executable-directory/working-directory
    // search tiers (they don't correspond to anything meaningful inside a Docker container).
    let mut config = config::Config::parse_for_sync_server(cli.config.path.as_deref())?;
    cli.config.apply_overrides(&mut config);

    let telemetry_level = Some(&config.logs_config().log());
    let log_file_path = config.logs_config().log_file_path();
    // Held for the lifetime of `main` -- dropping it stops the background worker that
    // flushes buffered log lines to `log_file_path` (when configured).
    let _log_guard = telemetry::init(telemetry_level, log_file_path, None, clock.clone())?;
    tracing::info!("Starting Sync Server with config: {:#?}", config);

    // The Sync Server's own durable Change Set log (ADR-0009) -- reuses lib-database's
    // conventions and migrations directly, pointed at its own `[sync-server] database_uri`,
    // never a Client's local `[General] file`.
    let database_connection =
        lib_database::DatabaseConnection::new(config.sync_server_config().database_uri()).await?;
    let database_pool = database_connection.into_pool();
    sqlx::migrate!("../../libs/lib-database/migrations/sync-server")
        .run(&database_pool)
        .await
        .map_err(lib_database::Error::from)?;
    let database_pool = Arc::new(database_pool);

    bootstrap_account(&database_pool).await?;

    // The JWT signing key is ephemeral, generated fresh in memory on every start (not
    // config-driven this cycle -- see ADR-0010/this ticket's Non-goals). Access tokens
    // are short-lived by design; the durable "stay logged in" property comes from the
    // refresh token, which is persisted in `sync_users.refresh_token_hash`, not this key.
    let signing_key_material = generate_signing_key();
    let interceptor_key = SecretString::from(signing_key_material.clone());
    let auth_state = auth::AuthState {
        pool: database_pool.clone(),
        codes: Arc::new(auth::CodeStore::new()),
        signing_key: SecretString::from(signing_key_material),
    };

    let addr: std::net::SocketAddr = config.sync_server_config().bind_address().parse()?;

    // `SyncService` (Push/Pull) is behind the auth interceptor -- FC-SYNC-007 protects
    // the sync endpoints; `UtilitiesService`/Ping stays open as a basic liveness check.
    let grpc_routes = Routes::new(UtilitiesServiceServer::new(UtilitiesService::default()))
        .add_service(SyncServiceServer::with_interceptor(
            SyncService::new(database_pool),
            auth::interceptor::AuthInterceptor::new(interceptor_key),
        ));

    // ADR-0010's "one listener, not two": merge the gRPC routes and the `/authorize`
    // + `/token` HTTP surface into a single axum `Router`, served from one Hyper
    // listener -- no second exposed port in the Docker image or Compose file.
    let router = grpc_routes
        .into_axum_router()
        .merge(auth::routes(auth_state));

    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("Sync Server (gRPC + auth HTTP) listening on {addr}");

    axum::serve(listener, router).await?;

    Ok(())
}

/// Generate a fresh random JWT signing key, base64url-encoded for use as a `SecretString`.
fn generate_signing_key() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Create the single bootstrap sync user on first run, if the `sync_users` table is empty.
async fn bootstrap_account(pool: &sqlx::SqlitePool) -> Result<()> {
    if lib_database::SyncUser::find_only(pool).await?.is_some() {
        return Ok(());
    }

    tracing::warn!(
        "No sync user provisioned yet -- bootstrapping the demo account '{BOOTSTRAP_USERNAME}'. \
         This is a fixed feasibility-cycle default, not a real credential -- see main.rs's \
         bootstrap constants."
    );

    let password_hash = auth::hash_password(&SecretString::from(BOOTSTRAP_PASSWORD.to_string()))?;
    #[expect(
        clippy::disallowed_methods,
        reason = "the Sync Server's auth reads the real time until it is handed the Clock (slice 2 of #1669, ADR-0066)"
    )]
    let now = lib_core::Timestamp::now();
    let sync_user = lib_database::SyncUser {
        id: lib_core::RowID::new(),
        username: BOOTSTRAP_USERNAME.to_string(),
        password_hash,
        refresh_token_hash: None,
        created_on: now,
        updated_on: now,
    };
    sync_user.insert(pool).await?;

    Ok(())
}
