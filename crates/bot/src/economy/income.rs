//! Watch-time income: who earns Faz-Tokens on each minute.

/// One member in a voice channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceMember {
    pub user_id: String,
    pub channel_id: String,
    pub is_bot: bool,
}

/// Returns the users that earn on this tick: each person in the voice
/// channel of the streamer, while the streamer shares the screen. The
/// streamer and bots earn nothing.
pub fn earners(
    streamer_id: &str,
    streamer_streaming: bool,
    streamer_channel: Option<&str>,
    members: &[VoiceMember],
) -> Vec<String> {
    let Some(channel) = streamer_channel else {
        return Vec::new();
    };
    if !streamer_streaming {
        return Vec::new();
    }
    let mut out: Vec<String> = members
        .iter()
        .filter(|m| m.channel_id == channel && !m.is_bot && m.user_id != streamer_id)
        .map(|m| m.user_id.clone())
        .collect();
    out.sort();
    out.dedup();
    out
}
