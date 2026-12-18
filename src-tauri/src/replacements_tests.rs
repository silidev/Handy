use super::*;

fn rule(from: &str, to: &str, whole_word: bool, case_sensitive: bool) -> ReplacementRule {
    ReplacementRule {
        from: from.to_string(),
        to: to.to_string(),
        whole_word,
        case_sensitive,
    }
}

#[test]
fn unicode_whole_word_and_case_sensitivity() {
    let rules = vec![
        rule("schön", "wunderbar", true, false),
        rule("Rappen", "Reppen", true, true),
        rule("rappen", "reppen", true, true),
        rule("Steierberg", "Steyerberg", false, false),
    ];

    assert_eq!(
        apply_replacements("Schön, schöner, Rappen, rappen, Steierberger!", &rules),
        "wunderbar, schöner, Reppen, reppen, Steyerberger!"
    );
}

#[test]
fn single_pass_longest_match_no_chaining() {
    let rules = vec![
        rule("a", "b", true, true),
        rule("b", "c", true, true),
        rule("Live", "Life", true, false),
        rule("Live Reminders", "Life Reminders App", true, false),
    ];

    assert_eq!(
        apply_replacements("a b Live Reminders", &rules),
        "b c Life Reminders App"
    );
}

#[test]
fn parse_and_format_dictate_tsv() {
    let tsv = "\u{feff}# from\tto\tword|any\tcase|nocase\r\n\
               Vollgas\tHolgers\tword\tcase\r\n\
               , Ausrufezeichen.\t!\tany\tnocase\r\n\
               STUS\tStus\tword\tnocase\r\n\
               \r\n";

    let parsed = parse_tsv(tsv);
    assert_eq!(parsed.len(), 3);
    assert_eq!(parsed[0], rule("Vollgas", "Holgers", true, true));
    assert_eq!(parsed[1], rule(", Ausrufezeichen.", "!", false, false));
    assert_eq!(parsed[2], rule("STUS", "Stus", true, false));

    let formatted = format_tsv(&parsed);
    assert_eq!(parse_tsv(&formatted), parsed);
}

#[test]
fn merge_keeps_existing_and_allows_distinct_case_rules() {
    let existing = vec![
        rule("STUS", "Stus", true, false),
        rule("Rappen", "Reppen", true, true),
    ];
    let incoming = vec![
        rule("stus", "OTHER", true, false),
        rule("rappen", "reppen", true, true),
        rule("Gitter", "Gitta", true, true),
    ];

    let (merged, added, skipped) = merge_replacements(&existing, &incoming);
    assert_eq!(added, 2);
    assert_eq!(skipped, 1);
    assert_eq!(merged.len(), 4);
    assert_eq!(merged[0].to, "Stus");
    assert_eq!(merged[2], rule("rappen", "reppen", true, true));
    assert_eq!(merged[3], rule("Gitter", "Gitta", true, true));
}
