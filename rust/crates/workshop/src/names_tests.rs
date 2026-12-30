use crate::{ScriptName, ScriptNameUse, ScriptNames, parse_workshop};
use ScriptNameUse::{Block, Call, Plain};

fn names(list: &[(&str, &str, ScriptNameUse)]) -> ScriptNames {
    ScriptNames::new(list.iter().map(|(name, english, used)| ScriptName {
        name: (*name).to_owned(),
        english: (*english).to_owned(),
        r#use: *used,
    }))
}

fn chinese() -> ScriptNames {
    names(&[
        ("设置", "settings", Block),
        ("变量", "variables", Block),
        ("全局", "global", Block),
        ("玩家", "player", Block),
        ("子程序", "subroutines", Block),
        ("子程序", "Subroutine", Plain),
        ("禁用", "disabled", Block),
        ("规则", "rule", Block),
        ("事件", "event", Block),
        ("条件", "conditions", Block),
        ("动作", "actions", Block),
        ("持续 - 每名玩家", "Ongoing - Each Player", Plain),
        ("全部", "All", Plain),
        ("队伍1", "Team 1", Plain),
        ("士兵：76", "Soldier: 76", Plain),
        ("英雄", "Hero", Call),
        ("事件玩家", "Event Player", Plain),
        ("所选英雄", "Hero Of", Call),
        ("全局变量", "Global Variable", Call),
        ("设置全局变量", "Set Global Variable", Call),
        ("设置玩家变量", "Set Player Variable", Call),
        ("生命值", "Health", Call),
        ("真", "True", Plain),
        ("如条件为“假”则中止", "Abort If Condition Is False", Plain),
        ("正在防守", "Is Team On Defense", Call),
        ("正在防守", "Defending", Plain),
        ("自定义字符串", "Custom String", Call),
        ("调用子程序", "Call Subroutine", Call),
    ])
}

const CHINESE: &str = r#"设置
{
    主程序 { 描述: "规则" }
}
变量
{
    全局:
        0: Best
    玩家:
        0: score
}
子程序
{
    0: Reset
}
// 规则 in a comment
规则("规则 \" 动作")
{
    事件
    {
        持续 - 每名玩家;
        队伍1;
        士兵：76;
    }
    条件
    {
        生命值(事件玩家) > 50;
        所选英雄(事件玩家) == 英雄(士兵：76);
    }
    动作
    {
        "生命值"
        设置玩家变量(事件玩家, score, 生命值(事件玩家));
        禁用 设置全局变量(Best, 真);
        全局.Best = 事件玩家.score;
        设置全局变量(Best, 自定义字符串("生命值 {0}", 全局变量(Best)));
        如条件为“假”则中止;
        调用子程序(Reset);
    }
}
规则("done")
{
    事件
    {
        子程序;
        Reset;
    }
}
"#;

const ENGLISH: &str = r#"settings
{
    main { Description: "规则" }
}
variables
{
    global:
        0: Best
    player:
        0: score
}
subroutines
{
    0: Reset
}
rule("规则 \" 动作")
{
    event
    {
        Ongoing - Each Player;
        Team 1;
        Soldier: 76;
    }
    conditions
    {
        Health(Event Player) > 50;
        Hero Of(Event Player) == Hero(Soldier: 76);
    }
    actions
    {
        "a comment"
        Set Player Variable(Event Player, score, Health(Event Player));
        disabled Set Global Variable(Best, True);
        Global.Best = Event Player.score;
        Set Global Variable(Best, Custom String("生命值 {0}", Global Variable(Best)));
        Abort If Condition Is False;
        Call Subroutine(Reset);
    }
}
rule("done")
{
    event
    {
        Subroutine;
        Reset;
    }
}
"#;

#[test]
fn a_localized_script_reads_like_the_english_one() {
    let localized = parse_workshop(&chinese().to_english(CHINESE)).expect("localized script");
    let english = parse_workshop(ENGLISH).expect("english script");
    assert!(english.rules.iter().all(|rule| !rule.disabled));
    assert_eq!(localized.rules, english.rules);
    assert_eq!(localized.global_vars, english.global_vars);
    assert_eq!(localized.player_vars, english.player_vars);
    assert_eq!(localized.unknown_names, english.unknown_names);
}

#[test]
fn lines_strings_and_comments_stay() {
    let english = chinese().to_english(CHINESE);
    assert_eq!(english.lines().count(), CHINESE.lines().count());
    assert!(english.contains("// 规则 in a comment"));
    assert!(english.contains(r#"rule("规则 \" 动作")"#));
    assert!(english.contains("\"生命值\"\n"));
}

#[test]
fn what_follows_a_word_picks_its_meaning() {
    let names = chinese();
    assert_eq!(names.to_english("子程序 {"), "subroutines {");
    assert_eq!(names.to_english("子程序;"), "Subroutine;");
    assert_eq!(
        names.to_english("正在防守(队伍1)"),
        "Is Team On Defense(Team 1)"
    );
    assert_eq!(names.to_english("(正在防守)"), "(Defending)");
}

#[test]
fn an_english_script_is_left_alone() {
    // A word can be one thing in English and another in the client's language.
    let names = names(&[("rule", "Health", Plain), ("Total", "Sum", Plain)]);
    assert_eq!(names.to_english(ENGLISH), ENGLISH);
    let script = "rule(\"Total\") { actions { Total; } }";
    assert_eq!(names.to_english(script), script);
}

#[test]
fn the_scripts_own_variables_keep_their_names() {
    let names = names(&[
        ("regla", "rule", Block),
        ("Vida", "Health", Call),
        ("Global", "global", Block),
        ("Rojo", "Red", Plain),
    ]);
    let script = "0: Rojo\n0: Vida\nregla { Vida(Rojo) + Global.Vida + Vida; }";
    assert_eq!(
        names.to_english(script),
        "0: Rojo\n0: Vida\nrule { Health(Rojo) + global.Vida + Vida; }"
    );
}

#[test]
fn curly_quotes_match_either_way() {
    let names = names(&[
        ("如条件为”真“则循环", "Loop If Condition Is True", Plain),
        ("“地平线”月球基地", "Horizon Lunar Colony", Plain),
    ]);
    assert_eq!(
        names.to_english("如条件为“真”则循环;"),
        "Loop If Condition Is True;"
    );
    assert_eq!(
        names.to_english("如条件为”真“则循环;"),
        "Loop If Condition Is True;"
    );
    assert_eq!(
        names.to_english("地图(“地平线”月球基地)"),
        "地图(Horizon Lunar Colony)"
    );
    assert_eq!(names.to_english("“未知”;"), "“未知”;");
}

#[test]
fn an_unlisted_word_only_switches_its_rule_off() {
    let script = "规则(\"a\") { 事件 { 持续 - 每名玩家; } 动作 { 未知动作(真); } }\n\
                  规则(\"b\") { 事件 { 持续 - 每名玩家; } 动作 { 设置全局变量(A, 真); } }";
    let program = parse_workshop(&chinese().to_english(script)).expect("script still loads");
    assert_eq!(
        program.unknown_names.keys().collect::<Vec<_>>(),
        ["未知动作"]
    );
    assert!(!program.rules[0].disabled_reasons.is_empty());
    assert!(program.rules[1].disabled_reasons.is_empty());
}
