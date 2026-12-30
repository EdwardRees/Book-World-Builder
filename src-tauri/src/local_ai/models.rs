//! The curated model table. Users never pick a model by name: the app picks from this table by the machine's RAM.
//!
//! Every entry is **Apache-2.0** (spec 5.4: the app downloads models for the user, so only permissively licensed
//! ones are listed). Sizes are the registry's exact download sizes (summed layer sizes of each manifest), used for the
//! disk check and the progress bar. Tags are pinned so a model cannot change underneath an index; the index is tied to
//! the downloaded digest anyway (see `service::embedding_id`).

pub const GIB: u64 = 1024 * 1024 * 1024;

/// Most tokens a reply may use. Also the room reserved inside the context window when capping inputs.
pub const MAX_OUTPUT_TOKENS: u32 = 2048;
pub const DEFAULT_OUTPUT_TOKENS: u32 = 1024;
/// A deliberately low estimate of characters per token, so an input that passes the cap really fits the window.
pub const CHARS_PER_TOKEN: usize = 3;

#[derive(Debug, PartialEq, Eq)]
pub struct EmbedSpec {
    pub tag: &'static str,
    pub size_bytes: u64,
    pub license: &'static str,
    /// nomic-embed-text is trained with task prefixes; extensions cannot see the model name, so the service adds them.
    pub query_prefix: &'static str,
    pub document_prefix: &'static str,
    /// Embedding context window (tokens), sent explicitly so a long chunk is never silently cut.
    pub num_ctx: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ChatSpec {
    pub tag: &'static str,
    pub size_bytes: u64,
    pub license: &'static str,
    /// Least installed RAM (bytes) at which this model is chosen. A machine reporting a little under its nominal size
    /// (an "8 GB" PC reports ~7.8 GiB) must still qualify, hence thresholds a little under round numbers.
    pub min_ram_bytes: u64,
    /// Context window sent explicitly on every request. Ollama's own default varies by version and silently truncates
    /// the front of an over-long prompt, which would drop the retrieved passages.
    pub num_ctx: u32,
}

impl ChatSpec {
    /// The most characters of input (all messages together) a request may carry and still fit `num_ctx` with room for
    /// the longest allowed reply.
    // The service now asks the plan's owned model; only the tests still call this one.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn max_input_chars(&self) -> usize {
        (self.num_ctx.saturating_sub(MAX_OUTPUT_TOKENS)) as usize * CHARS_PER_TOKEN
    }
}

pub static EMBED: EmbedSpec = EmbedSpec {
    tag: "nomic-embed-text:v1.5",
    size_bytes: 274_302_030,
    license: "Apache-2.0",
    query_prefix: "search_query: ",
    document_prefix: "search_document: ",
    num_ctx: 8192,
};

/// Smallest first. `qwen3:4b-instruct-2507` is the non-reasoning variant, so no reasoning text reaches the answer. The
/// larger tags are hybrid-reasoning models; the service sends `think: false` for all of them.
pub static CHAT_TIERS: [ChatSpec; 3] = [
    ChatSpec { tag: "qwen3:4b-instruct-2507-q4_K_M", size_bytes: 2_497_293_316, license: "Apache-2.0", min_ram_bytes: 7 * GIB, num_ctx: 8192 },
    ChatSpec { tag: "qwen3:8b", size_bytes: 5_225_387_677, license: "Apache-2.0", min_ram_bytes: 15 * GIB, num_ctx: 16384 },
    ChatSpec { tag: "qwen3:14b", size_bytes: 9_276_198_077, license: "Apache-2.0", min_ram_bytes: 30 * GIB, num_ctx: 16384 },
];

/// Largest context window offered for a custom chat model, and the one used until its own limit is known.
pub const CUSTOM_MAX_CTX: u32 = 16384;
pub const CUSTOM_DEFAULT_CTX: u32 = 8192;
/// Smallest window a custom chat model may have; below it the input cap would leave next to no room for the passages.
pub const CUSTOM_MIN_CTX: u32 = 4096;

/// The window used for a custom model, from what it reports: 0 or nothing means it did not say (the default), and
/// the result is capped at `CUSTOM_MAX_CTX`.
pub fn custom_window(reported: Option<u32>) -> u32 {
    reported.filter(|&c| c > 0).unwrap_or(CUSTOM_DEFAULT_CTX).min(CUSTOM_MAX_CTX)
}

/// The chat model in use. Owned, because a custom model's tag is not in the static table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatPlan {
    pub tag: String,
    pub num_ctx: u32,
    /// Download size; `None` means a custom model, which is never downloaded by the app.
    pub size_bytes: Option<u64>,
}

impl ChatPlan {
    /// Same formula as `ChatSpec::max_input_chars`.
    pub fn max_input_chars(&self) -> usize {
        (self.num_ctx.saturating_sub(MAX_OUTPUT_TOKENS)) as usize * CHARS_PER_TOKEN
    }
}

impl From<&ChatSpec> for ChatPlan {
    fn from(spec: &ChatSpec) -> Self {
        ChatPlan { tag: spec.tag.to_string(), num_ctx: spec.num_ctx, size_bytes: Some(spec.size_bytes) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub embed: &'static EmbedSpec,
    pub chat: ChatPlan,
}

/// The best model that fits, or `None` when the machine has too little memory for even the smallest (the dead-end
/// state of spec section 10: setup says so in plain words and `ai.status()` reports "unavailable").
pub fn choose(total_ram_bytes: u64) -> Option<Plan> {
    CHAT_TIERS
        .iter()
        .rev()
        .find(|c| total_ram_bytes >= c.min_ram_bytes)
        .map(|chat| Plan { embed: &EMBED, chat: chat.into() })
}

/// Finds a table entry again from a stored tag (the persisted plan). Unknown tags (a table that changed in an update)
/// give `None`, and the plan is simply chosen afresh.
pub fn plan_for_tags(embed: &str, chat: &str) -> Option<Plan> {
    if embed != EMBED.tag {
        return None;
    }
    CHAT_TIERS.iter().find(|c| c.tag == chat).map(|chat| Plan { embed: &EMBED, chat: chat.into() })
}

pub fn min_ram_bytes() -> u64 {
    CHAT_TIERS[0].min_ram_bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_largest_model_that_fits() {
        assert_eq!(choose(8 * GIB).unwrap().chat.tag, "qwen3:4b-instruct-2507-q4_K_M");
        assert_eq!(choose(16 * GIB).unwrap().chat.tag, "qwen3:8b");
        assert_eq!(choose(64 * GIB).unwrap().chat.tag, "qwen3:14b");
    }

    #[test]
    fn boundaries_are_inclusive_and_pcs_reporting_a_little_under_nominal_still_qualify() {
        assert_eq!(choose(7 * GIB).unwrap().chat.tag, CHAT_TIERS[0].tag);
        assert!(choose(7 * GIB - 1).is_none());
        // a nominal "8 GB" Windows laptop reports about 7.8 GiB, a "16 GB" one about 15.7 GiB, a "32 GB" one about 31.6 GiB
        let gib = |x: f64| (x * GIB as f64) as u64;
        assert_eq!(choose(gib(7.8)).unwrap().chat.tag, CHAT_TIERS[0].tag);
        assert_eq!(choose(gib(15.7)).unwrap().chat.tag, "qwen3:8b");
        assert_eq!(choose(gib(31.6)).unwrap().chat.tag, "qwen3:14b");
        assert_eq!(choose(15 * GIB).unwrap().chat.tag, "qwen3:8b");
        assert_eq!(choose(15 * GIB - 1).unwrap().chat.tag, CHAT_TIERS[0].tag);
        assert_eq!(choose(30 * GIB).unwrap().chat.tag, "qwen3:14b");
        assert_eq!(choose(30 * GIB - 1).unwrap().chat.tag, "qwen3:8b");
    }

    #[test]
    fn too_little_memory_is_a_dead_end_not_a_guess() {
        assert!(choose(0).is_none());
        assert!(choose(4 * GIB).is_none());
        assert!(choose(6 * GIB).is_none());
    }

    #[test]
    fn every_entry_is_permissively_licensed_and_tiers_are_ordered() {
        assert_eq!(EMBED.license, "Apache-2.0");
        for c in &CHAT_TIERS {
            assert_eq!(c.license, "Apache-2.0", "{}", c.tag);
        }
        for w in CHAT_TIERS.windows(2) {
            assert!(w[0].min_ram_bytes < w[1].min_ram_bytes);
            assert!(w[0].size_bytes < w[1].size_bytes);
        }
    }

    #[test]
    fn input_cap_leaves_room_for_the_longest_reply_inside_the_window() {
        for c in &CHAT_TIERS {
            let tokens_at_cap = c.max_input_chars() / CHARS_PER_TOKEN;
            assert!(tokens_at_cap as u32 + MAX_OUTPUT_TOKENS <= c.num_ctx, "{}", c.tag);
            assert!(c.max_input_chars() > 10_000, "a cap this small would make retrieval useless: {}", c.tag);
        }
    }

    #[test]
    fn a_stored_plan_round_trips_and_a_stale_one_is_dropped() {
        let p = choose(16 * GIB).unwrap();
        assert_eq!(plan_for_tags(p.embed.tag, &p.chat.tag), Some(p.clone()));
        assert_eq!(plan_for_tags(p.embed.tag, "qwen3:7b-removed"), None);
        assert_eq!(plan_for_tags("other-embed", &p.chat.tag), None);
    }
}
