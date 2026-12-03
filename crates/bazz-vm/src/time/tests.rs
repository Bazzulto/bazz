//! Tests of the calendar, the texts and the time zones.

use super::zone::Zone;
use super::*;

#[test]
fn day_numbers_start_at_year_one_and_match_the_known_days() {
    assert_eq!(days_from_civil(1, 1, 1), 0);
    assert_eq!(days_from_civil(1970, 1, 1), UNIX_DAY);
    assert_eq!(days_from_civil(2026, 12, 3), 739_952);
    assert_eq!(days_from_civil(9999, 12, 31), MAX_DAY);
    for days in [0, 1, 59, 60, 365, 366, 730_119, 739_952, MAX_DAY] {
        let (year, month, day) = civil_from_days(days);
        assert_eq!(days_from_civil(year, month, day), days);
    }
}

#[test]
fn leap_years_follow_the_gregorian_rule_even_before_1582() {
    assert!(is_leap(2000) && is_leap(2028) && is_leap(4));
    assert!(!is_leap(1900) && !is_leap(2027) && !is_leap(1500 + 1));
    assert_eq!(days_in_month(2028, 2), 29);
    assert_eq!(days_in_month(2027, 2), 28);
    assert_eq!(days_in_month(2027, 4), 30);
}

#[test]
fn the_week_starts_on_sunday_zero() {
    assert_eq!(day_of_week(days_from_civil(2026, 12, 3)), 4);
    assert_eq!(day_of_week(days_from_civil(1969, 7, 20)), 0);
    assert_eq!(day_of_week(0), 1);
}

#[test]
fn durations_show_days_hours_and_a_trimmed_fraction() {
    assert_eq!(duration_text(90 * NANOS), "00:01:30");
    assert_eq!(duration_text(26 * 3600 * NANOS), "1.02:00:00");
    assert_eq!(duration_text(NANOS + NANOS / 2), "00:00:01.5");
    assert_eq!(duration_text(-5 * NANOS), "-00:00:05");
    assert_eq!(duration_text(i64::MIN), "-106751.23:47:16.854775808");
}

#[test]
fn a_date_time_text_and_its_parse_agree() {
    let (seconds, nanosecond) = parse_date_time("2026-12-03T14:05:09.25Z").unwrap();
    let (days, nanos) = split_seconds(seconds, nanosecond);
    assert_eq!(date_text(days), "2026-12-03");
    assert_eq!(clock_text(nanos), "14:05:09.25");
}

#[test]
fn parse_reads_the_forms_of_the_spec_and_no_others() {
    let utc = parse_date_time("2026-12-03 15:05:09+01:00").unwrap();
    assert_eq!(utc, parse_date_time("2026-12-03T14:05:09Z").unwrap());
    assert_eq!(utc, parse_date_time("2026-12-03T14:05:09").unwrap());
    assert!(parse_date_time("2026-12-03").is_ok());
    for bad in [
        "3/12/2026",
        " 2026-12-03",
        "2026-12-03T14:05",
        "2026-12-3",
        "2026-12-03T14:05:09.Z",
        "2026-12-03T14:05:09ZZ",
    ] {
        assert_eq!(parse_date_time(bad), Err(ParseError::Form), "{bad}");
    }
    for missing in [
        "2026-02-30",
        "2026-12-03T24:00:00",
        "2026-13-01",
        "0000-01-01",
    ] {
        assert_eq!(
            parse_date_time(missing),
            Err(ParseError::Missing),
            "{missing}"
        );
    }
    assert_eq!(parse_time("14:05"), Ok(14 * 3600 * NANOS + 5 * 60 * NANOS));
    assert_eq!(parse_time("24:00"), Err(ParseError::Missing));
    assert_eq!(parse_time("2pm"), Err(ParseError::Form));
    assert_eq!(parse_date("2026-02-30"), Err(ParseError::Missing));
    assert_eq!(parse_date("3/12/2026"), Err(ParseError::Form));
}

#[test]
fn a_pattern_writes_each_directive_and_names_its_mistakes() {
    let moment = Moment {
        days: days_from_civil(2026, 12, 3),
        nanos_of_day: (14 * 3600 + 5 * 60 + 9) * NANOS + 250_000_000,
        abbreviation: "CET",
        offset_seconds: 3600,
    };
    let all = format_pattern(
        "%Y %y %m %d %H %M %S %f %j %A %a %B %b %h %Z %z %% [%n] [%t]",
        &moment,
    );
    assert_eq!(
        all.unwrap(),
        "2026 26 12 03 14 05 09 250000 337 Thursday Thu December Dec Dec CET +0100 % [\n] [\t]"
    );
    assert_eq!(
        format_pattern("%q", &moment),
        Err(PatternError::Unknown('q'))
    );
    assert_eq!(format_pattern("100%", &moment), Err(PatternError::Ends));
}

const NEW_YORK: &str = "EST5EDT,M3.2.0,M11.1.0";

fn unix(year: i64, month: i64, day: i64, hour: i64) -> i64 {
    (days_from_civil(year, month, day) - UNIX_DAY) * DAY_SECONDS + hour * 3600
}

#[test]
fn a_posix_rule_gives_standard_and_daylight_time() {
    let zone = Zone::from_posix(NEW_YORK).unwrap();
    let winter = zone.at(unix(2027, 1, 15, 12));
    assert_eq!(
        (
            winter.offset,
            winter.daylight_saving,
            winter.abbreviation.as_str()
        ),
        (-18_000, false, "EST")
    );
    let summer = zone.at(unix(2027, 7, 15, 12));
    assert_eq!(
        (
            summer.offset,
            summer.daylight_saving,
            summer.abbreviation.as_str()
        ),
        (-14_400, true, "EDT")
    );
    // 2027-03-14 02:00 EST is 07:00 UTC: the first second of daylight time.
    assert!(!zone.at(unix(2027, 3, 14, 7) - 1).daylight_saving);
    assert!(zone.at(unix(2027, 3, 14, 7)).daylight_saving);
}

#[test]
fn a_southern_rule_and_a_fixed_rule_work() {
    let sydney = Zone::from_posix("AEST-10AEDT,M10.1.0,M4.1.0/3").unwrap();
    assert!(sydney.at(unix(2027, 1, 15, 0)).daylight_saving);
    assert!(!sydney.at(unix(2027, 7, 15, 0)).daylight_saving);
    let tokyo = Zone::from_posix("JST-9").unwrap();
    assert_eq!(tokyo.at(0).offset, 9 * 3600);
    assert!(Zone::from_posix("Mars/Base").is_none());
    assert!(Zone::from_posix("EST5EDT,M13.2.0,M11.1.0").is_none());
    assert_eq!(
        Zone::from_posix("<+03>-3").unwrap().at(0).abbreviation,
        "+03"
    );
}

#[test]
fn the_clocks_that_jump_follow_the_java_rules() {
    let zone = Zone::from_posix(NEW_YORK).unwrap();
    let wall = |month, day, hour, minute: i64| unix(2027, month, day, hour) + minute * 60;
    // 02:30 on 2027-03-14 never shows: it is moved to the instant that shows 03:30 (EDT).
    let skipped = zone.local_to_utc(wall(3, 14, 2, 30));
    assert_eq!(skipped, unix(2027, 3, 14, 7) + 30 * 60);
    assert_eq!(zone.at(skipped).abbreviation, "EDT");
    // 01:30 on 2027-11-07 shows twice: the earlier instant, with the EDT offset.
    let repeated = zone.local_to_utc(wall(11, 7, 1, 30));
    assert_eq!(repeated, unix(2027, 11, 7, 5) + 30 * 60);
    assert_eq!(zone.at(repeated).offset, -14_400);
    // A time away from a change is the plain conversion.
    assert_eq!(zone.local_to_utc(wall(6, 1, 12, 0)), unix(2027, 6, 1, 16));
}

#[test]
fn a_tzif_file_is_read_with_its_footer() {
    // A version 2 file by hand: no transitions, one type (CET, +1h), and a footer.
    let mut file = Vec::new();
    for version in *b"22" {
        file.extend(b"TZif");
        file.push(version);
        file.extend([0; 15]);
        for count in [0u32, 0, 0, 0, 1, 4] {
            file.extend(count.to_be_bytes());
        }
        file.extend(3600i32.to_be_bytes());
        file.extend([0, 0]);
        file.extend(b"CET\0");
    }
    file.extend(b"\nCET-1\n");
    let zone = Zone::from_tzif(&file).unwrap();
    assert_eq!(zone.at(0).offset, 3600);
    assert_eq!(zone.at(0).abbreviation, "CET");
    assert!(Zone::from_tzif(b"not a zone file at all, not even close to it").is_none());
}
