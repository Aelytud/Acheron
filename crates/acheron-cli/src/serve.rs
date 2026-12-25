//! Startup of the server: builds the parts and connects them.

use std::sync::Arc;
use std::time::Duration;

use acheron_core::Config;
use acheron_core::access::{CATALOG, DEFAULT_ACCESS};
use acheron_core::ports::{Library, Metadata, Player, Store, StreamSource};
use acheron_db::{MIGRATIONS, MemoryStore, PostgresRbacStore, PostgresStore};
use acheron_library::{LibraryService, Seafile};
use acheron_playback::FfmpegPlayer;
use acheron_server::{AppState, Canvases, Pool, Sessions, SourceCheck, StoreTokenVerifier};
use acheron_sources::{AioStreams, StremioMetadata, http_client};
use anyhow::Context as _;
use kronos_config::{AppConfig as _, Source};
use kronos_rbac::{MemoryRbacStore, RbacService, RbacStore};
use tracing::{info, warn};

pub async fn serve(source: Source) -> anyhow::Result<()> {
    let cfg: Config = kronos_config::load(&source)?;
    kronos_telemetry::init_tracing(Config::APP, &cfg.telemetry)?;
    let metrics = kronos_telemetry::init_metrics()?;
    let shutdown = kronos_http::shutdown_token();
    let server = kronos_http::Server::new(cfg.server.clone()).with_metrics(metrics);

    let (store, groups) = open_stores(&cfg, &server).await?;
    let rbac = access_groups(groups, &cfg);
    rbac.ensure_defaults()
        .await
        .context("failed to initialize the access groups")?;

    let client = http_client()?;
    let metadata: Arc<dyn Metadata> = Arc::new(StremioMetadata::new(
        &client,
        &cfg.metadata,
        &cfg.aiostreams,
    )?);
    // An outage of AIOStreams shows on the status page. It is no readiness check: the library
    // and the watchlist keep working without it.
    let sources: Arc<dyn StreamSource> = Arc::new(AioStreams::new(&client, &cfg.aiostreams)?);
    if !sources.is_configured() {
        warn!("aiostreams is not configured: only files of the library can be played");
    }
    let player: Arc<dyn Player> = Arc::new(FfmpegPlayer::new(
        cfg.playback.clone(),
        shutdown.clone().cancelled_owned(),
    )?);
    let library = LibraryService::new(
        &cfg.library,
        Seafile::new(&cfg.seafile)?,
        Arc::clone(&store),
        Arc::clone(&metadata),
        Arc::clone(&player),
    );
    library.spawn(shutdown.clone().cancelled_owned());
    let library: Arc<dyn Library> = Arc::new(library);

    let auth = kronos_auth::Auth::builder(cfg.auth.clone(), &cfg.server)
        .api_tokens(Arc::new(StoreTokenVerifier(Arc::clone(&store))))
        .permission_resolver(Arc::new(rbac.clone()))
        .build()
        .context("failed to initialize authentication")?;
    let pool = Pool::default();
    if cfg.metadata.recommendations {
        pool.spawn(
            Arc::clone(&metadata),
            Duration::from_secs(cfg.metadata.cache_secs),
            shutdown.clone().cancelled_owned(),
        );
    }
    let state = AppState {
        config: Arc::new(cfg),
        metadata,
        sources,
        player,
        library,
        store,
        rbac,
        sessions: Sessions::default(),
        source_check: SourceCheck::default(),
        pool,
        canvases: Canvases::default(),
    };
    server
        .serve(auth.install(acheron_server::router(state)), shutdown)
        .await
}

async fn open_stores(
    cfg: &Config,
    server: &kronos_http::Server,
) -> anyhow::Result<(Arc<dyn Store>, Arc<dyn RbacStore>)> {
    if !cfg.database.is_configured() {
        warn!(
            "no database.url configured: progress, watchlists and access groups are lost on restart"
        );
        return Ok((
            Arc::new(MemoryStore::new()),
            Arc::new(MemoryRbacStore::new()),
        ));
    }
    let pool = kronos_db::connect(&cfg.database).await?;
    kronos_db::migrate(&pool, &MIGRATIONS, &cfg.database).await?;
    kronos_db::register_health(server.health(), pool.clone());
    info!("using PostgreSQL");
    Ok((
        Arc::new(PostgresStore::new(pool.clone())),
        Arc::new(PostgresRbacStore::new(pool)),
    ))
}

/// Members of the groups behind the `admin` role may do everything from the first start on.
fn access_groups(store: Arc<dyn RbacStore>, cfg: &Config) -> RbacService {
    let admins = cfg.auth.roles.get("admin").cloned().unwrap_or_default();
    RbacService::new(
        store,
        CATALOG,
        cfg.rbac.clone(),
        DEFAULT_ACCESS.iter().copied(),
        admins,
    )
    .with_directory(kronos_rbac::Directory::new(
        &cfg.rbac.directory,
        &cfg.auth.oidc,
    ))
}
