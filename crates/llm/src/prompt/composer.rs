pub const DEFAULT_MAX_TOKENS: usize = 8000;
pub const DEFAULT_CHARS_PER_TOKEN: f64 = 2.5;
const TRUNCATE_HEAD_RATIO: f64 = 0.7;
const TRUNCATED_MARKER: &str = "[...truncated...]";

#[derive(Debug, Clone)]
pub struct Fragment {
    pub key: String,
    pub priority: i32,
    pub text: String,
    pub required: bool,
    pub separator: &'static str,
}

impl Fragment {
    pub fn new(key: impl Into<String>, priority: i32, text: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            priority,
            text: text.into(),
            required: false,
            separator: "\n\n",
        }
    }

    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    pub fn with_separator(mut self, separator: &'static str) -> Self {
        self.separator = separator;
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PromptBudget {
    pub max_tokens: usize,
    pub chars_per_token: f64,
}

impl Default for PromptBudget {
    fn default() -> Self {
        Self {
            max_tokens: DEFAULT_MAX_TOKENS,
            chars_per_token: DEFAULT_CHARS_PER_TOKEN,
        }
    }
}

impl PromptBudget {
    pub fn new(max_tokens: usize) -> Self {
        Self {
            max_tokens,
            chars_per_token: DEFAULT_CHARS_PER_TOKEN,
        }
    }

    pub fn from_chars(max_chars: usize) -> Self {
        let chars_per_token = DEFAULT_CHARS_PER_TOKEN;
        Self {
            max_tokens: ((max_chars as f64) / chars_per_token).ceil() as usize,
            chars_per_token,
        }
    }

    fn max_chars(&self) -> usize {
        ((self.max_tokens as f64) * self.chars_per_token).floor() as usize
    }

    fn tokens(&self, chars: usize) -> usize {
        ((chars as f64) / self.chars_per_token).ceil() as usize
    }
}

pub fn estimate_tokens(text: &str) -> usize {
    let chars = text.chars().count();
    ((chars as f64) / DEFAULT_CHARS_PER_TOKEN).ceil() as usize
}

#[derive(Debug, Clone, Default)]
pub struct ComposedPrompt {
    pub text: String,
    pub used_tokens: usize,
    pub dropped: Vec<String>,
    pub truncated: bool,
    pub over_budget: bool,
}

pub fn compose(fragments: Vec<Fragment>, budget: &PromptBudget) -> ComposedPrompt {
    let mut kept: Vec<Fragment> = Vec::new();
    for fragment in fragments
        .into_iter()
        .filter(|fragment| !fragment.text.trim().is_empty())
    {
        match kept.iter_mut().find(|item| item.key == fragment.key) {
            Some(existing) => {
                if fragment.priority > existing.priority {
                    *existing = fragment;
                }
            }
            None => kept.push(fragment),
        }
    }
    kept.sort_by_key(|fragment| fragment.priority);

    let max_chars = budget.max_chars();
    let mut dropped: Vec<String> = Vec::new();
    let mut truncated = false;

    while rendered_chars(&kept) > max_chars {
        let droppable: Vec<usize> = kept
            .iter()
            .enumerate()
            .filter(|(_, fragment)| !fragment.required)
            .map(|(index, _)| index)
            .collect();

        if droppable.is_empty() {
            break;
        }

        if droppable.len() > 1 {
            let index = *droppable.last().expect("droppable 非空");
            dropped.push(kept.remove(index).key);
            continue;
        }

        let index = droppable[0];
        let others: Vec<&Fragment> = kept
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != index)
            .map(|(_, fragment)| fragment)
            .collect();
        let separator = if others.is_empty() {
            0
        } else {
            kept[index].separator.chars().count()
        };
        let allowed = max_chars.saturating_sub(rendered_chars_refs(&others) + separator);
        let (text, did_truncate) = truncate_middle(&kept[index].text, allowed);
        if text.is_empty() {
            dropped.push(kept.remove(index).key);
        } else {
            kept[index].text = text;
            truncated |= did_truncate;
        }
        break;
    }

    let text = render(&kept);
    let used_chars = text.chars().count();
    ComposedPrompt {
        text,
        used_tokens: budget.tokens(used_chars),
        dropped,
        truncated,
        over_budget: used_chars > max_chars,
    }
}

fn render(fragments: &[Fragment]) -> String {
    let mut text = String::new();
    for (index, fragment) in fragments.iter().enumerate() {
        if index > 0 {
            text.push_str(fragment.separator);
        }
        text.push_str(&fragment.text);
    }
    text
}

fn rendered_chars(fragments: &[Fragment]) -> usize {
    fragments
        .iter()
        .enumerate()
        .map(|(index, fragment)| {
            let separator = if index == 0 {
                0
            } else {
                fragment.separator.chars().count()
            };
            fragment.text.chars().count() + separator
        })
        .sum()
}

fn rendered_chars_refs(fragments: &[&Fragment]) -> usize {
    fragments
        .iter()
        .enumerate()
        .map(|(index, fragment)| {
            let separator = if index == 0 {
                0
            } else {
                fragment.separator.chars().count()
            };
            fragment.text.chars().count() + separator
        })
        .sum()
}

fn truncate_middle(text: &str, allowed: usize) -> (String, bool) {
    let total = text.chars().count();
    if total <= allowed {
        return (text.to_string(), false);
    }

    let marker_len = TRUNCATED_MARKER.chars().count();
    if allowed <= marker_len {
        return (String::new(), true);
    }

    let keep = allowed - marker_len;
    let head = ((keep as f64) * TRUNCATE_HEAD_RATIO).round() as usize;
    let tail = keep - head;
    let chars: Vec<char> = text.chars().collect();

    let mut out = String::with_capacity(allowed);
    out.extend(&chars[..head]);
    out.push_str(TRUNCATED_MARKER);
    out.extend(&chars[total - tail..]);
    (out, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fragment(key: &str, priority: i32, text: &str) -> Fragment {
        Fragment::new(key, priority, text)
    }

    #[test]
    fn compose_dedupes_same_key_keeping_highest_priority() {
        let out = compose(
            vec![
                fragment("session", 10, "old"),
                fragment("session", 20, "new"),
            ],
            &PromptBudget::new(1000),
        );

        assert_eq!(out.text, "new");
    }

    #[test]
    fn compose_keeps_everything_within_budget() {
        let out = compose(
            vec![
                fragment("session", 10, "session"),
                fragment("persona", 20, "persona"),
                fragment("skill", 30, "skill"),
            ],
            &PromptBudget::new(1000),
        );

        assert_eq!(out.text, "session\n\npersona\n\nskill");
        assert!(out.dropped.is_empty());
        assert!(!out.truncated);
        assert!(!out.over_budget);
    }

    #[test]
    fn compose_drops_lowest_priority_fragments_first() {
        let out = compose(
            vec![
                fragment("session", 10, &"s".repeat(120)),
                fragment("skill", 30, &"i".repeat(120)),
                fragment("memory", 40, &"m".repeat(120)),
            ],
            &PromptBudget::new(100),
        );

        assert_eq!(out.dropped, vec!["memory".to_string()]);
        assert!(!out.text.contains("mmm"));
        assert!(out.text.contains("sss"));
        assert!(out.text.contains("iii"));
        assert!(!out.truncated);
    }

    #[test]
    fn compose_never_drops_required_fragment() {
        let out = compose(
            vec![
                Fragment::new("core", 5, "SAFETY").required(),
                fragment("memory", 40, &"m".repeat(500)),
            ],
            &PromptBudget::new(1),
        );

        assert!(out.text.contains("SAFETY"));
        assert_eq!(out.dropped, vec!["memory".to_string()]);
        assert!(out.over_budget);
    }

    #[test]
    fn compose_truncates_the_last_droppable_fragment() {
        let out = compose(
            vec![
                Fragment::new("core", 5, "CORE").required(),
                fragment("session", 10, &"x".repeat(400)),
            ],
            &PromptBudget::new(40),
        );

        assert!(out.truncated);
        assert!(out.dropped.is_empty());
        assert!(out.text.starts_with("CORE"));
        assert!(out.text.contains(TRUNCATED_MARKER));
        assert!(out.used_tokens <= 40);
    }

    #[test]
    fn compose_reports_over_budget_when_only_required_exceeds() {
        let out = compose(
            vec![Fragment::new("core", 5, "SAFETY_BLOCK").required()],
            &PromptBudget::new(1),
        );

        assert_eq!(out.text, "SAFETY_BLOCK");
        assert!(out.over_budget);
        assert!(out.dropped.is_empty());
        assert!(!out.truncated);
    }
}
