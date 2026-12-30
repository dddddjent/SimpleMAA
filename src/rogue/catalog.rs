//! 国服选项取自 MAA v6.23.5 的 RoguelikeTaskUserControlModel.cs。
//! 分队和职业组按游戏中的文字匹配，模式编号按 RoguelikeConfig.h::is_valid_mode。

pub const THEMES: [(&str, &str); 6] = [
    ("Phantom", "傀影"),
    ("Mizuki", "水月"),
    ("Sami", "萨米"),
    ("Sarkaz", "萨卡兹"),
    ("JieGarden", "界园"),
    ("BlackFlow", "黑流树海"),
];

pub fn max_difficulty(theme: &str) -> i32 {
    match theme {
        "Phantom" | "Sami" => 15,
        "Mizuki" | "Sarkaz" | "JieGarden" => 18,
        "BlackFlow" => 16,
        _ => panic!("未知肉鸽主题 {theme}"),
    }
}

pub fn modes(theme: &str) -> &'static [(i32, &'static str)] {
    const EXP: (i32, &str) = (0, "刷等级");
    const INVEST: (i32, &str) = (1, "刷源石锭");
    const START: (i32, &str) = (4, "刷开局");
    const MONTHLY: (i32, &str) = (6, "月度小队");
    const DEEP: (i32, &str) = (7, "深入调查");

    match theme {
        "Phantom" | "Mizuki" => &[EXP, INVEST, START, MONTHLY, DEEP],
        "Sami" => &[EXP, INVEST, START, MONTHLY, DEEP, (5, "刷坍缩范式")],
        "Sarkaz" => &[EXP, INVEST, START, MONTHLY, DEEP, (10001, "快速通过第一层")],
        "JieGarden" => &[EXP, INVEST, START, MONTHLY, DEEP, (20001, "刷常乐节点")],
        "BlackFlow" => &[EXP, INVEST, (30001, "刷襁褓动物"), (30003, "刷开局")],
        _ => panic!("未知肉鸽主题 {theme}"),
    }
}

pub fn roles(theme: &str) -> &'static [&'static str] {
    match theme {
        "Phantom" | "Mizuki" | "Sami" | "Sarkaz" => {
            &["先手必胜", "稳扎稳打", "取长补短", "随心所欲"]
        }
        "JieGarden" | "BlackFlow" => &[
            "先手必胜",
            "稳扎稳打",
            "取长补短",
            "灵活部署",
            "坚不可摧",
            "随心所欲",
        ],
        _ => panic!("未知肉鸽主题 {theme}"),
    }
}

// 原版顺序为主题分队、六个通用分队、最后是高规格分队（黑流树海除外）。
pub fn squads(theme: &str) -> &'static [&'static str] {
    match theme {
        "Phantom" => &[
            "集群分队",
            "矛头分队",
            "研究分队",
            "指挥分队",
            "后勤分队",
            "突击战术分队",
            "堡垒战术分队",
            "远程战术分队",
            "破坏战术分队",
            "高规格分队",
        ],
        "Mizuki" => &[
            "集群分队",
            "矛头分队",
            "心胜于物分队",
            "物尽其用分队",
            "以人为本分队",
            "研究分队",
            "指挥分队",
            "后勤分队",
            "突击战术分队",
            "堡垒战术分队",
            "远程战术分队",
            "破坏战术分队",
            "高规格分队",
        ],
        "Sami" => &[
            "集群分队",
            "矛头分队",
            "永恒狩猎分队",
            "生活至上分队",
            "科学主义分队",
            "特训分队",
            "指挥分队",
            "后勤分队",
            "突击战术分队",
            "堡垒战术分队",
            "远程战术分队",
            "破坏战术分队",
            "高规格分队",
        ],
        "Sarkaz" => &[
            "集群分队",
            "矛头分队",
            "魂灵护送分队",
            "博闻广记分队",
            "蓝图测绘分队",
            "因地制宜分队",
            "异想天开分队",
            "点刺成锭分队",
            "拟态学者分队",
            "专业人士分队",
            "指挥分队",
            "后勤分队",
            "突击战术分队",
            "堡垒战术分队",
            "远程战术分队",
            "破坏战术分队",
            "高规格分队",
        ],
        "JieGarden" => &[
            "特勤分队",
            "高台突破分队",
            "地面突破分队",
            "游客分队",
            "司岁台分队",
            "天师府分队",
            "花团锦簇分队",
            "棋行险着分队",
            "岁影回音分队",
            "代理人分队",
            "知学分队",
            "商贾分队",
            "指挥分队",
            "后勤分队",
            "突击战术分队",
            "堡垒战术分队",
            "远程战术分队",
            "破坏战术分队",
            "高规格分队",
        ],
        "BlackFlow" => &[
            "特勤分队",
            "矛头分队",
            "高台突破分队",
            "地面突破分队",
            "本源研修分队",
            "文明开化分队",
            "开拓者分队",
            "多边贸易分队",
            "地质调查分队",
            "团结阵线分队",
            "踏足遍历分队",
            "指挥分队",
            "后勤分队",
            "突击战术分队",
            "堡垒战术分队",
            "远程战术分队",
            "破坏战术分队",
        ],
        _ => panic!("未知肉鸽主题 {theme}"),
    }
}
