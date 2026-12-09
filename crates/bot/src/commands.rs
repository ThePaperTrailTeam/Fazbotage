//! The Discord commands, the shop buttons and the feed messages.

use std::sync::Arc;

use fazbotage_protocol::effect::{EffectId, Key};
use poise::serenity_prelude as serenity;

use crate::shop::{Outcome, Overrides, Shop, outcome_text};

/// The state that each command can read.
pub struct Data {
    pub shop: Arc<Shop>,
    pub feed: serenity::ChannelId,
    /// The Discord user ID of the streamer.
    pub streamer: u64,
}

/// Lets only the streamer or a member with Manage Server run a command.
pub async fn streamer_or_admin(ctx: Context<'_>) -> Result<bool, Error> {
    if ctx.author().id.get() == ctx.data().streamer {
        return Ok(true);
    }
    let admin = match ctx.author_member().await {
        Some(m) => m.permissions.is_some_and(|p| p.manage_guild()),
        None => false,
    };
    if !admin {
        ctx.send(
            poise::CreateReply::default()
                .content("Only the streamer or an admin can do that.")
                .ephemeral(true),
        )
        .await?;
    }
    Ok(admin)
}

pub type Error = anyhow::Error;
pub type Context<'a> = poise::Context<'a, Data, Error>;

/// The prefix of each shop button ID.
pub const BUTTON_PREFIX: &str = "fzb:effect:";
/// The prefix of each pool button ID: `fzb:pool:<pool id>:<amount>`.
pub const POOL_PREFIX: &str = "fzb:pool:";
/// The chip-in amounts on each pool message.
pub const POOL_AMOUNTS: [i64; 3] = [25, 100, 250];

#[derive(Debug, Clone, Copy, poise::ChoiceParameter)]
pub enum EffectChoice {
    #[name = "Reverse arrows"]
    ReverseArrows,
    #[name = "Lock a key"]
    LockKey,
    #[name = "Input delay"]
    InputDelay,
    #[name = "TV static"]
    TvStatic,
    #[name = "Screen shake"]
    ScreenShake,
    #[name = "Low battery"]
    LowBattery,
    #[name = "Jumpscare"]
    Jumpscare,
    #[name = "Heal the enemy"]
    HealEnemy,
    #[name = "Party member to 1 HP"]
    OneHp,
    #[name = "Swap two party members"]
    SwapParty,
    #[name = "Unequip a chip"]
    UnequipChip,
    #[name = "Randomize the party"]
    RandomizeParty,
    #[name = "Force an encounter"]
    ForceEncounter,
    #[name = "Hard mode"]
    HardMode,
}

impl From<EffectChoice> for EffectId {
    fn from(c: EffectChoice) -> EffectId {
        match c {
            EffectChoice::ReverseArrows => EffectId::ReverseArrows,
            EffectChoice::LockKey => EffectId::LockKey,
            EffectChoice::InputDelay => EffectId::InputDelay,
            EffectChoice::TvStatic => EffectId::TvStatic,
            EffectChoice::ScreenShake => EffectId::ScreenShake,
            EffectChoice::LowBattery => EffectId::LowBattery,
            EffectChoice::Jumpscare => EffectId::Jumpscare,
            EffectChoice::HealEnemy => EffectId::HealEnemy,
            EffectChoice::OneHp => EffectId::OneHp,
            EffectChoice::SwapParty => EffectId::SwapParty,
            EffectChoice::UnequipChip => EffectId::UnequipChip,
            EffectChoice::RandomizeParty => EffectId::RandomizeParty,
            EffectChoice::ForceEncounter => EffectId::ForceEncounter,
            EffectChoice::HardMode => EffectId::HardMode,
        }
    }
}

#[derive(Debug, Clone, Copy, poise::ChoiceParameter)]
pub enum KeyChoice {
    Up,
    Down,
    Left,
    Right,
    W,
    A,
    S,
    D,
    Enter,
    Space,
}

impl From<KeyChoice> for Key {
    fn from(k: KeyChoice) -> Key {
        match k {
            KeyChoice::Up => Key::Up,
            KeyChoice::Down => Key::Down,
            KeyChoice::Left => Key::Left,
            KeyChoice::Right => Key::Right,
            KeyChoice::W => Key::W,
            KeyChoice::A => Key::A,
            KeyChoice::S => Key::S,
            KeyChoice::D => Key::D,
            KeyChoice::Enter => Key::Enter,
            KeyChoice::Space => Key::Space,
        }
    }
}

/// Posts the sabotage shop with one button for each effect.
#[poise::command(slash_command, guild_only)]
pub async fn shop(ctx: Context<'_>) -> Result<(), Error> {
    let buttons: Vec<serenity::CreateButton> = EffectId::all()
        .iter()
        .map(|id| {
            let label = match ctx.data().shop.price(*id) {
                Some(cost) => format!("{} ({cost})", id.label()),
                None => format!("{} (not for sale)", id.label()),
            };
            serenity::CreateButton::new(format!("{BUTTON_PREFIX}{}", id.as_str()))
                .label(label)
                .style(serenity::ButtonStyle::Danger)
        })
        .collect();
    let rows = buttons
        .chunks(5)
        .map(|c| serenity::CreateActionRow::Buttons(c.to_vec()))
        .collect();
    let reply = poise::CreateReply::default()
        .content("**Sabotage shop.** Press a button to hit the streamer.")
        .components(rows);
    ctx.send(reply).await?;
    Ok(())
}

/// Sabotages the run with your own values.
#[poise::command(slash_command, guild_only)]
#[allow(clippy::too_many_arguments)]
pub async fn sabotage(
    ctx: Context<'_>,
    #[description = "The effect"] effect: EffectChoice,
    #[description = "How long, in seconds"] duration_s: Option<u32>,
    #[description = "The key to lock"] key: Option<KeyChoice>,
    #[description = "Static strength, 1 to 3"] intensity: Option<u32>,
    #[description = "Shake strength, 1 to 3"] strength: Option<u32>,
    #[description = "Input delay in ms, 100 to 800"] delay_ms: Option<u32>,
    #[description = "Party or enemy slot, from 0"] slot: Option<u32>,
    #[description = "First party slot to swap, 0 to 7"] a: Option<u32>,
    #[description = "Second party slot to swap, 0 to 7"] b: Option<u32>,
) -> Result<(), Error> {
    let id: EffectId = effect.into();
    let overrides = Overrides {
        duration_s,
        key: key.map(Into::into),
        intensity,
        strength,
        delay_ms,
        slot,
        a,
        b,
    };
    let req = ctx.data().shop.request_for(id, &overrides);
    ctx.defer_ephemeral().await?;
    let user = ctx.author().id;
    let outcome = ctx.data().shop.purchase(&user.to_string(), req).await;
    post_feed(ctx.serenity_context(), ctx.data(), user, id, &outcome).await;
    ctx.send(
        poise::CreateReply::default()
            .content(outcome_text(&outcome))
            .ephemeral(true),
    )
    .await?;
    Ok(())
}

/// Shows your Faz-Token balance.
#[poise::command(slash_command, guild_only, ephemeral)]
pub async fn balance(ctx: Context<'_>) -> Result<(), Error> {
    let u = crate::economy::wallet::user(&ctx.data().shop.db, &ctx.author().id.to_string()).await?;
    ctx.say(format!(
        "You have **{}** Faz-Tokens. You earned {} and spent {} in all.",
        u.balance, u.earned, u.spent
    ))
    .await?;
    Ok(())
}

/// Shows the top saboteurs and the richest viewers.
#[poise::command(slash_command, guild_only)]
pub async fn leaderboard(ctx: Context<'_>) -> Result<(), Error> {
    let db = &ctx.data().shop.db;
    let spent = crate::economy::wallet::top(db, "spent", 10).await?;
    let rich = crate::economy::wallet::top(db, "balance", 10).await?;
    let fmt = |rows: &[(String, i64)]| {
        if rows.is_empty() {
            return "Nobody yet.".to_string();
        }
        rows.iter()
            .enumerate()
            .map(|(i, (id, n))| format!("{}. <@{id}> {n}", i + 1))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let embed = serenity::CreateEmbed::new()
        .title("Leaderboard")
        .field("Top saboteurs (spent)", fmt(&spent), true)
        .field("Most Faz-Tokens", fmt(&rich), true);
    ctx.send(
        poise::CreateReply::default()
            .embed(embed)
            .allowed_mentions(serenity::CreateAllowedMentions::new()),
    )
    .await?;
    Ok(())
}

/// Starts or ends a run.
#[poise::command(slash_command, guild_only, subcommands("run_start", "run_end"))]
pub async fn run(_ctx: Context<'_>) -> Result<(), Error> {
    Ok(())
}

/// Starts a run. The recap at the end counts only this run.
#[poise::command(
    slash_command,
    guild_only,
    rename = "start",
    check = "streamer_or_admin"
)]
pub async fn run_start(ctx: Context<'_>) -> Result<(), Error> {
    let now = crate::shop::now_ms() as i64;
    match crate::session::start_run(&ctx.data().shop.db, now).await {
        Ok(id) => {
            ctx.say(format!("Run {id} starts now. Sabotage away."))
                .await?;
        }
        Err(e) => {
            ctx.send(
                poise::CreateReply::default()
                    .content(e.to_string())
                    .ephemeral(true),
            )
            .await?;
        }
    }
    Ok(())
}

/// Ends the run and posts the recap.
#[poise::command(slash_command, guild_only, rename = "end", check = "streamer_or_admin")]
pub async fn run_end(ctx: Context<'_>) -> Result<(), Error> {
    let now = crate::shop::now_ms() as i64;
    match crate::session::end_run(&ctx.data().shop.db, now).await {
        Ok(recap) => {
            let embed = to_embed(&crate::session::render_recap(&recap));
            ctx.send(
                poise::CreateReply::default()
                    .embed(embed)
                    .allowed_mentions(serenity::CreateAllowedMentions::new()),
            )
            .await?;
        }
        Err(e) => {
            ctx.send(
                poise::CreateReply::default()
                    .content(e.to_string())
                    .ephemeral(true),
            )
            .await?;
        }
    }
    Ok(())
}

/// Turns a plain embed into a Discord embed.
pub fn to_embed(spec: &crate::state_embed::EmbedSpec) -> serenity::CreateEmbed {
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

/// Admin commands for the shop.
#[poise::command(
    slash_command,
    guild_only,
    default_member_permissions = "MANAGE_GUILD",
    check = "streamer_or_admin",
    subcommands(
        "admin_pause",
        "admin_resume",
        "admin_cost",
        "admin_ban",
        "admin_unban",
        "admin_give"
    )
)]
pub async fn admin(_ctx: Context<'_>) -> Result<(), Error> {
    Ok(())
}

async fn admin_reply(ctx: Context<'_>, text: String, feed: Option<String>) -> Result<(), Error> {
    if let Some(f) = feed {
        say(ctx.serenity_context(), ctx.data().feed, f).await;
    }
    ctx.send(poise::CreateReply::default().content(text).ephemeral(true))
        .await?;
    Ok(())
}

/// Pauses the shop. Nobody can buy or chip in.
#[poise::command(
    slash_command,
    guild_only,
    rename = "pause",
    check = "streamer_or_admin"
)]
pub async fn admin_pause(ctx: Context<'_>) -> Result<(), Error> {
    ctx.data().shop.set_paused(true).await?;
    admin_reply(
        ctx,
        "The shop is paused.".into(),
        Some("An admin paused the shop.".into()),
    )
    .await
}

/// Opens the shop again.
#[poise::command(
    slash_command,
    guild_only,
    rename = "resume",
    check = "streamer_or_admin"
)]
pub async fn admin_resume(ctx: Context<'_>) -> Result<(), Error> {
    ctx.data().shop.set_paused(false).await?;
    admin_reply(
        ctx,
        "The shop is open.".into(),
        Some("The shop is open again.".into()),
    )
    .await
}

/// Sets the cost of an effect now. Leave the amount out to use economy.toml.
#[poise::command(
    slash_command,
    guild_only,
    rename = "cost",
    check = "streamer_or_admin"
)]
pub async fn admin_cost(
    ctx: Context<'_>,
    #[description = "The effect"] effect: EffectChoice,
    #[description = "The new cost, 1 to 100000"] amount: Option<i64>,
) -> Result<(), Error> {
    let id: EffectId = effect.into();
    match ctx.data().shop.set_cost(id, amount).await {
        Ok(()) => {
            let cost = ctx.data().shop.price(id).unwrap_or(0);
            admin_reply(
                ctx,
                format!("{} now costs {cost}.", id.label()),
                Some(format!("**{}** now costs {cost} Faz-Tokens.", id.label())),
            )
            .await
        }
        Err(e) => admin_reply(ctx, e.to_string(), None).await,
    }
}

/// Bans a user from the shop.
#[poise::command(slash_command, guild_only, rename = "ban", check = "streamer_or_admin")]
pub async fn admin_ban(
    ctx: Context<'_>,
    #[description = "The user"] user: serenity::User,
) -> Result<(), Error> {
    crate::admin::set_banned(&ctx.data().shop.db, &user.id.to_string(), true).await?;
    admin_reply(
        ctx,
        format!("<@{}> cannot use the shop now.", user.id),
        None,
    )
    .await
}

/// Lets a banned user use the shop again.
#[poise::command(
    slash_command,
    guild_only,
    rename = "unban",
    check = "streamer_or_admin"
)]
pub async fn admin_unban(
    ctx: Context<'_>,
    #[description = "The user"] user: serenity::User,
) -> Result<(), Error> {
    crate::admin::set_banned(&ctx.data().shop.db, &user.id.to_string(), false).await?;
    admin_reply(ctx, format!("<@{}> can use the shop again.", user.id), None).await
}

/// Gives Faz-Tokens to a user. A negative amount takes them away.
#[poise::command(
    slash_command,
    guild_only,
    rename = "give",
    check = "streamer_or_admin"
)]
pub async fn admin_give(
    ctx: Context<'_>,
    #[description = "The user"] user: serenity::User,
    #[description = "The amount. Negative takes tokens away."] amount: i64,
) -> Result<(), Error> {
    let now = crate::shop::now_ms() as i64;
    let after = crate::admin::give(
        &ctx.data().shop.db,
        &user.id.to_string(),
        amount,
        "admin give",
        now,
    )
    .await?;
    admin_reply(
        ctx,
        format!("<@{}> now has {after} Faz-Tokens.", user.id),
        None,
    )
    .await
}

/// Pools of Faz-Tokens for ULTIMATE effects.
#[poise::command(slash_command, guild_only, subcommands("pool_start"))]
pub async fn pool(_ctx: Context<'_>) -> Result<(), Error> {
    Ok(())
}

/// Opens a pool for an ULTIMATE effect. Everyone can chip in.
#[poise::command(slash_command, guild_only, rename = "start")]
pub async fn pool_start(
    ctx: Context<'_>,
    #[description = "The ULTIMATE effect"] effect: EffectChoice,
) -> Result<(), Error> {
    use crate::economy::config::Tier;
    let id: EffectId = effect.into();
    let shop = &ctx.data().shop;
    let tier = shop.economy.effects.get(&id).map(|e| e.tier);
    if tier != Some(Tier::Ultimate) {
        ctx.send(
            poise::CreateReply::default()
                .content("That is not an ULTIMATE effect. Buy it directly.")
                .ephemeral(true),
        )
        .await?;
        return Ok(());
    }
    let Some(target) = shop.price(id) else {
        return Ok(());
    };
    let params = serde_json::to_string(&shop.request_for(id, &Overrides::default()))?;
    let now = crate::shop::now_ms() as i64;
    let pool_id =
        match crate::economy::pool::open_pool(&shop.db, id.as_str(), &params, target, now).await {
            Ok(p) => p,
            Err(e) => {
                ctx.send(
                    poise::CreateReply::default()
                        .content(e.to_string())
                        .ephemeral(true),
                )
                .await?;
                return Ok(());
            }
        };
    let buttons = POOL_AMOUNTS
        .iter()
        .map(|a| {
            serenity::CreateButton::new(format!("{POOL_PREFIX}{pool_id}:{a}"))
                .label(format!("Chip in {a}"))
                .style(serenity::ButtonStyle::Primary)
        })
        .collect();
    let minutes = shop.economy.pool_timeout_s / 60;
    let reply = poise::CreateReply::default()
        .content(format!(
            "**ULTIMATE pool: {}.** {target} Faz-Tokens needed. It closes in {minutes} min. If it does not fill, everyone gets their Faz-Tokens back.",
            id.label()
        ))
        .components(vec![serenity::CreateActionRow::Buttons(buttons)]);
    ctx.send(reply).await?;
    Ok(())
}

/// Handles a press of a pool button.
async fn on_pool_button(
    ctx: &serenity::Context,
    data: &Data,
    press: &serenity::ComponentInteraction,
    rest: &str,
) -> Result<(), Error> {
    use crate::economy::pool::{PoolState, get_pool};
    use crate::shop::PoolFire;
    let mut parts = rest.split(':');
    let (Some(Ok(pool_id)), Some(Ok(amount))) = (
        parts.next().map(str::parse::<i64>),
        parts.next().map(str::parse::<i64>),
    ) else {
        return Ok(());
    };
    if !POOL_AMOUNTS.contains(&amount) {
        return Ok(());
    }
    press.defer_ephemeral(&ctx.http).await?;
    let user = press.user.id;
    let now = crate::shop::now_ms() as i64;
    let text = {
        match data
            .shop
            .chip_in(pool_id, &user.to_string(), amount, now)
            .await
        {
            Ok(PoolState::Open { raised, target }) => {
                format!("You chipped in. The pool has {raised} of {target}.")
            }
            Ok(PoolState::Full) => {
                let effect = get_pool(&data.shop.db, pool_id)
                    .await
                    .ok()
                    .flatten()
                    .and_then(|p| p.effect.parse::<EffectId>().ok());
                let label = effect.map(|e| e.label()).unwrap_or("the effect");
                match data.shop.fire_pool(pool_id).await {
                    PoolFire::Applied => {
                        say(
                            ctx,
                            data.feed,
                            format!("The pool is full. **{label}** hits the streamer."),
                        )
                        .await;
                        "The pool is full. It fired.".into()
                    }
                    PoolFire::Shielded => {
                        say(
                            ctx,
                            data.feed,
                            format!(
                                "The pool for **{label}** was full, but the streamer had a shield."
                            ),
                        )
                        .await;
                        "The pool fired, but a shield blocked it.".into()
                    }
                    PoolFire::Refunded(why) => {
                        say(ctx, data.feed, format!("The pool for **{label}** did not run. Everyone got their Faz-Tokens back.")).await;
                        why
                    }
                }
            }
            Err(e) => e.to_string(),
        }
    };
    press
        .create_followup(
            &ctx.http,
            serenity::CreateInteractionResponseFollowup::new()
                .content(text)
                .ephemeral(true),
        )
        .await?;
    Ok(())
}

/// Handles a press of a shop button.
pub async fn on_button(
    ctx: &serenity::Context,
    data: &Data,
    press: &serenity::ComponentInteraction,
) -> Result<(), Error> {
    if let Some(rest) = press.data.custom_id.strip_prefix(POOL_PREFIX) {
        return on_pool_button(ctx, data, press, rest).await;
    }
    let Some(name) = press.data.custom_id.strip_prefix(BUTTON_PREFIX) else {
        return Ok(());
    };
    let Ok(id) = name.parse::<EffectId>() else {
        return Ok(());
    };
    press.defer_ephemeral(&ctx.http).await?;
    let user = press.user.id;
    let outcome = data
        .shop
        .purchase(
            &user.to_string(),
            data.shop.request_for(id, &Overrides::default()),
        )
        .await;
    post_feed(ctx, data, user, id, &outcome).await;
    press
        .create_followup(
            &ctx.http,
            serenity::CreateInteractionResponseFollowup::new()
                .content(outcome_text(&outcome))
                .ephemeral(true),
        )
        .await?;
    Ok(())
}

async fn post_feed(
    ctx: &serenity::Context,
    data: &Data,
    user: serenity::UserId,
    id: EffectId,
    outcome: &Outcome,
) {
    let text = match outcome {
        Outcome::Applied { cost } => {
            format!("<@{user}> used **{}** (-{cost} Faz-Tokens).", id.label())
        }
        Outcome::Shielded { .. } => {
            format!(
                "<@{user}> tried **{}**, but the streamer had a shield.",
                id.label()
            )
        }
        _ => return,
    };
    say(ctx, data.feed, text).await;
}

/// Posts a feed line. It shows mentions as names but pings nobody.
pub async fn say(ctx: &serenity::Context, channel: serenity::ChannelId, text: String) {
    let msg = serenity::CreateMessage::new()
        .content(text)
        .allowed_mentions(serenity::CreateAllowedMentions::new());
    if let Err(e) = channel.send_message(&ctx.http, msg).await {
        tracing::error!("cannot post to the feed: {e}");
    }
}
