#![allow(unreachable_code)]

use teloxide::utils::command::BotCommands;

#[derive(BotCommands, Clone, Debug)]
#[command(
    rename_rule = "lowercase",
    description = "🐺 ANUBIS Core — command list:"
)]
pub enum Command {
    // ── Getting started ─────────────────────────────────────────────────────
    #[command(description = "🐺 Start ANUBIS Core")]
    Start,

    #[command(description = "❓ Show this help message")]
    Help,

    // ── Conversation ────────────────────────────────────────────────────────────
    #[command(description = "🧠 Ask ANUBIS a question: /ask <text>")]
    Ask(String),

    #[command(description = "🔊 Hear a response spoken aloud: /speak <text>")]
    Speak(String),

    // ── Voice & language ────────────────────────────────────────────────────
    #[command(description = "🎙 Choose the engine voice: /voices")]
    Voices,

    #[command(description = "🌐 Change language: /lang")]
    Lang,

    #[command(description = "🎓 Toggle optional teacher mode: /teacher on|off")]
    Teacher(String),

    #[command(description = "🔄 Reset conversation: /reset")]
    Reset,

    // ── Account ─────────────────────────────────────────────────────────────
    #[command(description = "⭐ Check your credits and daily usage")]
    Credits,

    #[command(description = "💳 Buy more credits with Telegram Stars")]
    Upgrade,

    #[command(description = "📊 Your usage stats")]
    Mystats,
}
