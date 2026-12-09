//! The Fazbotage Discord bot program.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Context as _;
use fazbotage_bot::commands::{self, Data, Error};
use fazbotage_bot::config;
use fazbotage_bot::db;
use fazbotage_bot::link::AgentLink;
use fazbotage_bot::shop::Shop;
use fazbotage_bot::state_embed::{EmbedSpec, render_state};
use fazbotage_protocol::message::{AgentMsg, EventKind};
use poise::serenity_prelude as serenity;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let path: PathBuf = std::env::args_os()
        .nth(1)
        .map(Into::into)
        .unwrap_or_else(|| "config/bot.toml".into());
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("cannot read {}", path.display()))?;
    let cfg = config::load(&text).with_context(|| format!("{} is not valid", path.display()))?;

    let pool = db::open(&cfg.database_url)
        .await
        .context("cannot open the database")?;
    let link = AgentLink::bind(cfg.link_addr, cfg.secret.clone()).await?;
    tracing::info!("waiting for the agent on {}", link.local_addr());

    let econ_path = std::env::args_os()
        .nth(2)
        .map(PathBuf::from)
        .unwrap_or_else(|| "config/economy.toml".into());
    let econ_text = std::fs::read_to_string(&econ_path)
        .with_context(|| format!("cannot read {}", econ_path.display()))?;
    let economy = fazbotage_bot::economy::config::load_economy(&econ_text)
        .with_context(|| format!("{} is not valid", econ_path.display()))?;
    let income_per_minute = economy.income_per_minute;
    let income_pool = pool.clone();
    let shop = Arc::new(Shop::new(link.clone(), pool, economy));
    let feed = serenity::ChannelId::new(cfg.feed_channel_id);
    let guild = serenity::GuildId::new(cfg.guild_id);
    let state_channel = cfg.state_channel_id;
    let streamer = cfg.streamer_id;
    let state_interval = std::time::Duration::from_secs(cfg.state_embed_interval_s);

    let framework = poise::Framework::builder()
        .options(poise::FrameworkOptions {
            commands: vec![
                commands::shop(),
                commands::sabotage(),
                commands::balance(),
                commands::leaderboard(),
            ],
            event_handler: |fctx, event| {
                Box::pin(async move {
                    if let serenity::FullEvent::InteractionCreate {
                        interaction: serenity::Interaction::Component(press),
                    } = event
                    {
                        commands::on_button(fctx.serenity_context, fctx.user_data, press).await?;
                    }
                    Ok::<(), Error>(())
                })
            },
            ..Default::default()
        })
        .setup(move |ctx, _ready, framework| {
            Box::pin(async move {
                poise::builtins::register_in_guild(ctx, &framework.options().commands, guild)
                    .await?;
                spawn_agent_events(
                    ctx.clone(),
                    link.clone(),
                    feed,
                    shop.clone(),
                    guild,
                    streamer,
                );
                spawn_income(ctx.clone(), income_pool, guild, streamer, income_per_minute);
                spawn_pool_expiry(ctx.clone(), shop.clone(), feed);
                if let Some(id) = state_channel {
                    spawn_state_embed(
                        ctx.clone(),
                        link,
                        serenity::ChannelId::new(id),
                        state_interval,
                    );
                }
                tracing::info!("the bot is ready");
                Ok(Data { shop, feed })
            })
        })
        .build();

    let intents = serenity::GatewayIntents::non_privileged();
    let mut client = serenity::ClientBuilder::new(&cfg.discord_token, intents)
        .framework(framework)
        .await?;
    client.start().await?;
    Ok(())
}

/// Posts game and agent events to the feed. A wipe starts the mercy window
/// and pays the loss bonus.
fn spawn_agent_events(
    ctx: serenity::Context,
    link: AgentLink,
    feed: serenity::ChannelId,
    shop: Arc<Shop>,
    guild: serenity::GuildId,
    streamer: u64,
) {
    let mut events = link.events();
    tokio::spawn(async move {
        loop {
            let msg = match events.recv().await {
                Ok(m) => m,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => return,
            };
            let AgentMsg::Event { kind } = msg else {
                continue;
            };
            let text = match kind {
                EventKind::KillswitchOn => {
                    "The streamer pulled the kill switch. The shop is closed.".to_string()
                }
                EventKind::KillswitchOff => {
                    "The kill switch is off. The shop is open again.".to_string()
                }
                EventKind::ShieldUsed => "A streamer shield blocked a sabotage.".to_string(),
                EventKind::ShieldEarned => {
                    "The streamer won a battle and earned a shield.".to_string()
                }
                EventKind::BattleWon => continue,
                EventKind::Wipe => {
                    let ids = voice_earners(&ctx, guild, streamer);
                    let now = fazbotage_bot::shop::now_ms();
                    if let Err(e) = shop.on_wipe(&ids, now).await {
                        tracing::error!("cannot pay the loss bonus: {e}");
                    }
                    format!(
                        "The streamer wiped! {} watchers get {} Faz-Tokens. HP effects wait {} s.",
                        ids.len(),
                        shop.economy.loss_bonus,
                        shop.economy.mercy_after_wipe_s
                    )
                }
            };
            commands::say(&ctx, feed, text).await;
        }
    });
}

fn to_embed(spec: &EmbedSpec) -> serenity::CreateEmbed {
    let mut e = serenity::CreateEmbed::new()
        .title(&spec.title)
        .colour(spec.color);
    if !spec.description.is_empty() {
        e = e.description(&spec.description);
    }
    for (name, value, inline) in &spec.fields {
        e = e.field(name, value, *inline);
    }
    e
}

/// Keeps one message in the state channel up to date with the game state.
fn spawn_state_embed(
    ctx: serenity::Context,
    link: AgentLink,
    channel: serenity::ChannelId,
    every: std::time::Duration,
) {
    let mut events = link.events();
    tokio::spawn(async move {
        let mut latest = fazbotage_protocol::state::GameState::default();
        let mut shown: Option<EmbedSpec> = None;
        let mut message: Option<serenity::MessageId> = None;
        let mut tick = tokio::time::interval(every);
        loop {
            tokio::select! {
                msg = events.recv() => match msg {
                    Ok(AgentMsg::State { state }) => latest = state,
                    Ok(_) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(_) => return,
                },
                _ = tick.tick() => {
                    let spec = render_state(&latest);
                    if shown.as_ref() == Some(&spec) {
                        continue;
                    }
                    let embed = to_embed(&spec);
                    let result = match message {
                        Some(id) => channel
                            .edit_message(&ctx.http, id, serenity::EditMessage::new().embed(embed))
                            .await
                            .map(|m| m.id),
                        None => channel
                            .send_message(&ctx.http, serenity::CreateMessage::new().embed(embed))
                            .await
                            .map(|m| m.id),
                    };
                    match result {
                        Ok(id) => {
                            message = Some(id);
                            shown = Some(spec);
                        }
                        Err(e) => {
                            tracing::error!("cannot update the state embed: {e}");
                            message = None;
                        }
                    }
                }
            }
        }
    });
}

/// Pays watch-time income each minute to the users in the voice channel of
/// the streamer, while the streamer shares the screen.
fn spawn_income(
    ctx: serenity::Context,
    db: sqlx::SqlitePool,
    guild: serenity::GuildId,
    streamer: u64,
    amount: i64,
) {
    if streamer == 0 || amount <= 0 {
        tracing::warn!("streamer_id is 0, so watch-time income is off");
        return;
    }
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(60));
        tick.tick().await;
        loop {
            tick.tick().await;
            let ids = voice_earners(&ctx, guild, streamer);
            let now = fazbotage_bot::shop::now_ms() as i64;
            if let Err(e) =
                fazbotage_bot::economy::wallet::credit(&db, &ids, amount, "watch time", now).await
            {
                tracing::error!("cannot pay watch-time income: {e}");
            }
        }
    });
}

/// Returns the users that earn now: the people in the voice channel of the
/// streamer, while the streamer shares the screen.
fn voice_earners(ctx: &serenity::Context, guild: serenity::GuildId, streamer: u64) -> Vec<String> {
    use fazbotage_bot::economy::income::{VoiceMember, earners};
    if streamer == 0 {
        return Vec::new();
    }
    let Some(g) = ctx.cache.guild(guild) else {
        return Vec::new();
    };
    let me = g.voice_states.get(&serenity::UserId::new(streamer));
    let streaming = me.and_then(|v| v.self_stream).unwrap_or(false);
    let channel = me.and_then(|v| v.channel_id).map(|c| c.to_string());
    let members: Vec<VoiceMember> = g
        .voice_states
        .values()
        .filter_map(|v| {
            let ch = v.channel_id?;
            let is_bot = v
                .member
                .as_ref()
                .map(|m| m.user.bot)
                .or_else(|| g.members.get(&v.user_id).map(|m| m.user.bot))
                .unwrap_or(false);
            Some(VoiceMember {
                user_id: v.user_id.to_string(),
                channel_id: ch.to_string(),
                is_bot,
            })
        })
        .collect();
    earners(
        &streamer.to_string(),
        streaming,
        channel.as_deref(),
        &members,
    )
}

/// Closes and refunds each pool that ran out of time.
fn spawn_pool_expiry(ctx: serenity::Context, shop: Arc<Shop>, feed: serenity::ChannelId) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(10));
        loop {
            tick.tick().await;
            let now = fazbotage_bot::shop::now_ms() as i64;
            match fazbotage_bot::economy::pool::expire_pools(
                &shop.db,
                now,
                shop.economy.pool_timeout_s,
            )
            .await
            {
                Ok(ids) => {
                    for id in ids {
                        let text = format!(
                            "Pool {id} ran out of time. Everyone got their Faz-Tokens back."
                        );
                        commands::say(&ctx, feed, text).await;
                    }
                }
                Err(e) => tracing::error!("cannot expire pools: {e}"),
            }
        }
    });
}
