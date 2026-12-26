//! Relative dates in Romanian or English, following the chosen language. Pure functions: "today" is always passed in.

use chrono::{Datelike, NaiveDate, Weekday};

use crate::i18n::{lang, Lang};

const WEEKDAYS: [&str; 7] = ["luni", "marți", "miercuri", "joi", "vineri", "sâmbătă", "duminică"];
const MONTHS: [&str; 12] = [
    "ian", "feb", "mar", "apr", "mai", "iun", "iul", "aug", "sep", "oct", "nov", "dec",
];

const MONTHS_LONG: [&str; 12] = [
    "ianuarie",
    "februarie",
    "martie",
    "aprilie",
    "mai",
    "iunie",
    "iulie",
    "august",
    "septembrie",
    "octombrie",
    "noiembrie",
    "decembrie",
];

const WEEKDAYS_EN: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const MONTHS_EN: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const MONTHS_LONG_EN: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn weekday_name(day: Weekday) -> &'static str {
    let names = if lang() == Lang::En { &WEEKDAYS_EN } else { &WEEKDAYS };
    names[day.num_days_from_monday() as usize]
}

fn month_short(date: NaiveDate) -> &'static str {
    let names = if lang() == Lang::En { &MONTHS_EN } else { &MONTHS };
    names[date.month0() as usize]
}

fn month_long(date: NaiveDate) -> &'static str {
    let names = if lang() == Lang::En {
        &MONTHS_LONG_EN
    } else {
        &MONTHS_LONG
    };
    names[date.month0() as usize]
}

/// "decembrie 2026" (or "December 2026"), for the title of the small calendar.
pub fn month_year(date: NaiveDate) -> String {
    let month = month_long(date);
    let mut chars = month.chars();
    let head: String = chars.next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
    format!("{head}{} {}", chars.as_str(), date.year())
}

/// The seven weekday initials, Monday first.
pub fn weekday_initials() -> [&'static str; 7] {
    if lang() == Lang::En {
        ["M", "T", "W", "T", "F", "S", "S"]
    } else {
        ["L", "M", "M", "J", "V", "S", "D"]
    }
}

/// "1 zi", "5 zile", "20 de zile", "101 zile".
pub fn days_phrase(n: i64) -> String {
    let n = n.abs();
    if lang() == Lang::En {
        return if n == 1 {
            "1 day".to_string()
        } else {
            format!("{n} days")
        };
    }
    match n {
        1 => "1 zi".to_string(),
        _ if n % 100 == 0 || n % 100 >= 20 => format!("{n} de zile"),
        _ => format!("{n} zile"),
    }
}

/// "12 mar", or "12 mar 2027" when the year is not the current one.
pub fn short_date(date: NaiveDate, today: NaiveDate) -> String {
    let base = format!("{} {}", date.day(), month_short(date));
    if date.year() == today.year() {
        base
    } else {
        format!("{base} {}", date.year())
    }
}

/// "18 decembrie" (no year), for the sign-up pill.
pub fn long_day_month(date: NaiveDate) -> String {
    format!("{} {}", date.day(), month_long(date))
}

/// "Azi", "Mâine", "Joi": the name of a day within the next week, as a heading.
pub fn day_heading(day: NaiveDate, today: NaiveDate) -> String {
    let name = due_label(day, today);
    let mut chars = name.chars();
    let head: String = chars.next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
    format!("{head}{}", chars.as_str())
}

/// "Vineri, 11 decembrie 2026".
pub fn long_date(date: NaiveDate) -> String {
    let weekday = weekday_name(date.weekday());
    let mut chars = weekday.chars();
    let head: String = chars.next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
    format!(
        "{head}{}, {} {} {}",
        chars.as_str(),
        date.day(),
        month_long(date),
        date.year()
    )
}

/// A due date: "întârziat 2 zile", "azi", "mâine", "luni" (within the next week), else "12 mar".
pub fn due_label(due: NaiveDate, today: NaiveDate) -> String {
    let diff = (due - today).num_days();
    match diff {
        d if d < 0 && lang() == Lang::En => format!("overdue {}", days_phrase(d)),
        d if d < 0 => format!("întârziat {}", days_phrase(d)),
        0 if lang() == Lang::En => "today".to_string(),
        0 => "azi".to_string(),
        1 if lang() == Lang::En => "tomorrow".to_string(),
        1 => "mâine".to_string(),
        2..=6 => weekday_name(due.weekday()).to_string(),
        _ => short_date(due, today),
    }
}

/// A date in the past: "azi", "ieri", "acum 3 zile" (within a week), else "12 mar". Future dates read as dates.
pub fn past_label(date: NaiveDate, today: NaiveDate) -> String {
    let diff = (today - date).num_days();
    match diff {
        0 if lang() == Lang::En => "today".to_string(),
        0 => "azi".to_string(),
        1 if lang() == Lang::En => "yesterday".to_string(),
        1 => "ieri".to_string(),
        2..=6 if lang() == Lang::En => format!("{} ago", days_phrase(diff)),
        2..=6 => format!("acum {}", days_phrase(diff)),
        _ => short_date(date, today),
    }
}

/// True when a due date is before today.
pub fn is_overdue(due: NaiveDate, today: NaiveDate) -> bool {
    due < today
}

/// Parses `YYYY-MM-DD`, tolerating surrounding spaces.
pub fn parse_iso(text: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").ok()
}

/// The date part of a stored timestamp such as `2026-03-01T09:00:00Z`.
pub fn date_of_timestamp(stamp: &str) -> Option<NaiveDate> {
    planner_core::local_date(stamp)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    // 2026-11-16 is a Monday.
    const TODAY: (i32, u32, u32) = (2026, 11, 16);

    fn today() -> NaiveDate {
        d(TODAY.0, TODAY.1, TODAY.2)
    }

    #[test]
    fn long_date_in_romanian() {
        assert_eq!(
            long_date(NaiveDate::from_ymd_opt(2026, 12, 11).unwrap()),
            "Vineri, 11 decembrie 2026"
        );
        assert_eq!(
            long_date(NaiveDate::from_ymd_opt(2027, 3, 1).unwrap()),
            "Luni, 1 martie 2027"
        );
        assert_eq!(
            long_date(NaiveDate::from_ymd_opt(2026, 11, 22).unwrap()),
            "Duminică, 22 noiembrie 2026"
        );
    }

    #[test]
    fn plural_forms() {
        assert_eq!(days_phrase(1), "1 zi");
        assert_eq!(days_phrase(2), "2 zile");
        assert_eq!(days_phrase(19), "19 zile");
        assert_eq!(days_phrase(20), "20 de zile");
        assert_eq!(days_phrase(21), "21 de zile");
        assert_eq!(days_phrase(100), "100 de zile");
        assert_eq!(days_phrase(101), "101 zile");
        assert_eq!(days_phrase(119), "119 zile");
        assert_eq!(days_phrase(-3), "3 zile");
    }

    #[test]
    fn due_labels() {
        assert_eq!(due_label(d(2026, 11, 14), today()), "întârziat 2 zile");
        assert_eq!(due_label(d(2026, 11, 15), today()), "întârziat 1 zi");
        assert_eq!(due_label(d(2026, 10, 1), today()), "întârziat 46 de zile");
        assert_eq!(due_label(today(), today()), "azi");
        assert_eq!(due_label(d(2026, 11, 17), today()), "mâine");
        assert_eq!(due_label(d(2026, 11, 18), today()), "miercuri");
        assert_eq!(due_label(d(2026, 11, 22), today()), "duminică");
        assert_eq!(due_label(d(2026, 11, 23), today()), "23 nov");
        assert_eq!(due_label(d(2027, 1, 5), today()), "5 ian 2027");
    }

    #[test]
    fn past_labels() {
        assert_eq!(past_label(today(), today()), "azi");
        assert_eq!(past_label(d(2026, 11, 15), today()), "ieri");
        assert_eq!(past_label(d(2026, 11, 13), today()), "acum 3 zile");
        assert_eq!(past_label(d(2026, 11, 9), today()), "9 nov");
        assert_eq!(past_label(d(2025, 12, 31), today()), "31 dec 2025");
        assert_eq!(past_label(d(2026, 11, 20), today()), "20 nov");
    }

    #[test]
    fn weekday_names_cover_the_week() {
        let names: Vec<_> = (0..7)
            .map(|i| weekday_name((d(2026, 11, 16) + chrono::Duration::days(i)).weekday()))
            .collect();
        assert_eq!(names, WEEKDAYS);
    }

    #[test]
    fn overdue_and_parsing() {
        assert!(is_overdue(d(2026, 11, 15), today()));
        assert!(!is_overdue(today(), today()));
        assert_eq!(parse_iso(" 2026-03-01 "), Some(d(2026, 3, 1)));
        assert_eq!(parse_iso("1.3.2026"), None);
        assert_eq!(date_of_timestamp("2026-03-01T09:00:00Z"), Some(d(2026, 3, 1)));
        assert_eq!(date_of_timestamp("x"), None);
    }
}
