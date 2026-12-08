//! Rule matching, wildcard evaluation, and multiplicative volume math.

use crate::model::{AudioSession, EffectiveVolume, Rule};

/// Case-insensitive wildcard matcher supporting `*` (matches zero or more characters).
///
/// An empty pattern or `*` matches any string.
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pat = pattern.trim();
    if pat.is_empty() || pat == "*" {
        return true;
    }

    let p: Vec<char> = pat.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();

    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_idx: Option<usize> = None;
    let mut match_ti = 0usize;

    while ti < t.len() {
        if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_idx = Some(pi);
            match_ti = ti;
            pi += 1;
        } else if let Some(s) = star_idx {
            pi = s + 1;
            match_ti += 1;
            ti = match_ti;
        } else {
            return false;
        }
    }

    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }

    pi == p.len()
}

/// Extracts the filename component of a Windows or Unix path.
fn exe_basename(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Returns `true` if `rule` matches `session` on both executable pattern and window title.
pub fn rule_matches_session(rule: &Rule, session: &AudioSession) -> bool {
    let exe_ok = wildcard_match(&rule.exe_pattern, &session.exe)
        || wildcard_match(&rule.exe_pattern, exe_basename(&session.exe));

    if !exe_ok {
        return false;
    }

    let title_filter = rule.title_contains.trim();
    if title_filter.is_empty() {
        return true;
    }

    session
        .title
        .to_lowercase()
        .contains(&title_filter.to_lowercase())
}

/// Computes the effective WASAPI output volume and mute state for a rule,
/// optionally multiplied by its parent group's volume and mute state.
pub fn compute_effective_volume(
    rule_volume: f32,
    rule_muted: bool,
    group: Option<(f32, bool)>,
) -> EffectiveVolume {
    let rv = rule_volume.clamp(0.0, 1.0);
    match group {
        None => EffectiveVolume {
            volume: if rule_muted { 0.0 } else { rv },
            muted: rule_muted,
        },
        Some((group_volume, group_muted)) => {
            let gv = group_volume.clamp(0.0, 1.0);
            let muted = rule_muted || group_muted;
            EffectiveVolume {
                volume: if muted { 0.0 } else { (rv * gv).clamp(0.0, 1.0) },
                muted,
            }
        }
    }
}

/// Back-calculates a rule's own volume when an external volume change occurs in Windows.
///
/// For a grouped rule, divides `actual_volume` by `group_volume` and clamps to `0.0..=1.0`.
/// If `group_volume` is zero (or near zero), preserves `current_rule_volume` to avoid division by zero.
pub fn back_calculate_rule_volume(
    actual_volume: f32,
    group_volume: Option<f32>,
    current_rule_volume: f32,
) -> f32 {
    let actual = actual_volume.clamp(0.0, 1.0);
    match group_volume {
        None => actual,
        Some(gv) if gv > 1e-4 => (actual / gv).clamp(0.0, 1.0),
        Some(_) => current_rule_volume.clamp(0.0, 1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Group, GroupId, MixerConfig, MixerItem, RuleId, SessionId};

    #[test]
    fn wildcard_matches_case_insensitively() {
        assert!(wildcard_match("", "anything.exe"));
        assert!(wildcard_match("*", "anything.exe"));
        assert!(wildcard_match("javaw.exe", "JAVAW.EXE"));
        assert!(wildcard_match(
            "*steamapps*",
            r"C:\Program Files (x86)\Steam\steamapps\common\EldenRing\eldenring.exe"
        ));
        assert!(!wildcard_match("javaw.exe", "java.exe"));
    }

    #[test]
    fn rule_matches_basename_and_title() {
        let rule = Rule::new(RuleId(1), "Minecraft", "javaw.exe", "Minecraft", 0.5);
        let mc = AudioSession {
            id: SessionId(1),
            pid: 100,
            exe: r"C:\Program Files\Java\bin\javaw.exe".into(),
            title: "Minecraft 1.21.4 - Multiplayer".into(),
            volume: 1.0,
            muted: false,
        };
        let idea = AudioSession {
            id: SessionId(2),
            pid: 101,
            exe: r"C:\Program Files\Java\bin\javaw.exe".into(),
            title: "IntelliJ IDEA".into(),
            volume: 1.0,
            muted: false,
        };
        assert!(rule_matches_session(&rule, &mc));
        assert!(!rule_matches_session(&rule, &idea));
    }

    #[test]
    fn multiplicative_math_and_mute_propagation() {
        let eff = compute_effective_volume(0.5, false, Some((0.5, false)));
        assert_eq!(eff.percent(), 25);
        assert!(!eff.muted);

        let group_muted = compute_effective_volume(0.5, false, Some((0.5, true)));
        assert_eq!(group_muted.percent(), 0);
        assert!(group_muted.muted);

        let rule_muted = compute_effective_volume(0.5, true, Some((0.8, false)));
        assert_eq!(rule_muted.percent(), 0);
        assert!(rule_muted.muted);
    }

    #[test]
    fn back_calculation_handles_zero_group() {
        assert!((back_calculate_rule_volume(0.25, Some(0.5), 0.5) - 0.5).abs() < 1e-5);
        assert!((back_calculate_rule_volume(0.8, Some(0.5), 0.5) - 1.0).abs() < 1e-5);
        assert!((back_calculate_rule_volume(0.4, Some(0.0), 0.65) - 0.65).abs() < 1e-5);
        assert!((back_calculate_rule_volume(0.4, None, 0.65) - 0.4).abs() < 1e-5);
    }

    #[test]
    fn top_to_bottom_priority_resolution() {
        let config = MixerConfig {
            master_volume: 1.0,
            master_muted: false,
            check_updates_on_startup: true,
            items: vec![
                MixerItem::Group(Group::new(
                    GroupId(1),
                    "Games",
                    0.5,
                    vec![Rule::new(RuleId(1), "Minecraft", "javaw.exe", "Minecraft", 0.5)],
                )),
                MixerItem::Rule(Rule::new(RuleId(2), "Java (Other)", "javaw.exe", "", 0.6)),
                MixerItem::Rule(Rule::new(RuleId(3), "Everything Else", "", "", 0.8)),
            ],
        };

        let mc = AudioSession {
            id: SessionId(1),
            pid: 1,
            exe: "javaw.exe".into(),
            title: "Minecraft 1.21".into(),
            volume: 1.0,
            muted: false,
        };
        let hit = config.match_session(&mc).expect("should match Minecraft");
        assert_eq!(hit.rule_id, RuleId(1));
        assert_eq!(hit.priority, 1);
        assert_eq!(hit.effective.percent(), 25);
    }
}
