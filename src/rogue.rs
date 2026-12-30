use anyhow::{Result, ensure};
use serde_json::{Value, json};

pub fn params() -> Value {
    json!({
        "mode": 0,
        "theme": "BlackFlow",
        "difficulty": 1,
        "starts_count": 999999,
        "investment_enabled": true,
        "blackflow_strategy": "ending1",
        "investment_with_more_score": false,
        // 刷等级模式下，原版 GUI 不使用投资模式的次数上限。
        "investments_count": i32::MAX,
        "stop_when_investment_full": false,
        "squad": "指挥分队",
        "roles": "随心所欲",
        "core_char_list": [{"name": "维什戴尔", "use_support": false}],
        "stop_at_final_boss": false,
        "stop_at_max_level": false,
        "use_nonfriend_support": false,
        "refresh_trader_with_dice": false
    })
}

pub fn validate(p: &Value) -> Result<()> {
    ensure!(
        p["starts_count"]
            .as_i64()
            .is_some_and(|n| (1..=i64::from(i32::MAX)).contains(&n)),
        "肉鸽探索次数应大于 0 且不超过 2147483647"
    );
    ensure!(
        p["difficulty"]
            .as_i64()
            .is_some_and(|n| (-1..=16).contains(&n) || n == i64::from(i32::MAX)),
        "黑流树海难度应为当前、最高或 N0 到 N16"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blackflow_preset_and_limits() {
        let mut p = params();
        assert_eq!(p["starts_count"], 999999);
        assert_eq!(p["investments_count"], i32::MAX);
        assert_eq!(p["core_char_list"][0]["name"], "维什戴尔");
        validate(&p).unwrap();
        for difficulty in [-1, 0, 16, i32::MAX] {
            p["difficulty"] = json!(difficulty);
            validate(&p).unwrap();
        }
        p["difficulty"] = json!(17);
        assert!(validate(&p).is_err());
        p["difficulty"] = json!(1);
        p["starts_count"] = json!(0);
        assert!(validate(&p).is_err());
    }
}
