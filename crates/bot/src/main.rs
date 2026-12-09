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

    let shop = Arc::new(Shop::new(link.clone(), pool, cfg.global_cooldown_s));
    let feed = serenity::ChannelId::new(cfg.feed_channel_id);
    let guild = serenity::GuildId::new(cfg.guild_id);
    let state_channel = cfg.state_channel_id;
    let state_interval = std::time::Duration::from_secs(cfg.state_embed_interval_s);

    let framework = poise::Framework::builder()
        .options(poise::FrameworkOptions {
            commands: vec![commands::shop(), commands::sabotage()],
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
                spawn_agent_events(ctx.clone(), link.clone(), feed);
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

/// Posts the kill switch changes to the feed.
fn spawn_agent_events(ctx: serenity::Context, link: AgentLink, feed: serenity::ChannelId) {
    let mut events = link.events();
    tokio::spawn(async move {
        while let Ok(msg) = events.recv().await {
            let text = match msg {
                AgentMsg::Event {
                    kind: EventKind::KillswitchOn,
                } => "The streamer pulled the kill switch. The shop is closed.",
                AgentMsg::Event {
                    kind: EventKind::KillswitchOff,
                } => "The kill switch is off. The shop is open again.",
                _ => continue,
            };
            commands::say(&ctx, feed, text.to_string()).await;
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
