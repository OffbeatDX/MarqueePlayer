//! Month and weekday names and the dates written with them, in the language shown (the
//! catalogs say the order: "24 Nov" in British English, "Nov 24" in American). Listening,
//! View metadata and the scan's history use them. Days are numbered from 1, months from 1 to
//! 12, weekdays from Monday (0) to Sunday (6).

/// "January".
pub fn month(m: u32) -> String {
    match m {
        1 => tr!("January"),
        2 => tr!("February"),
        3 => tr!("March"),
        4 => tr!("April"),
        5 => tr!("May"),
        6 => tr!("June"),
        7 => tr!("July"),
        8 => tr!("August"),
        9 => tr!("September"),
        10 => tr!("October"),
        11 => tr!("November"),
        _ => tr!("December"),
    }
}

/// "Jan".
pub fn month_short(m: u32) -> String {
    match m {
        1 => tr!("short month" => "Jan"),
        2 => tr!("short month" => "Feb"),
        3 => tr!("short month" => "Mar"),
        4 => tr!("short month" => "Apr"),
        5 => tr!("short month" => "May"),
        6 => tr!("short month" => "Jun"),
        7 => tr!("short month" => "Jul"),
        8 => tr!("short month" => "Aug"),
        9 => tr!("short month" => "Sep"),
        10 => tr!("short month" => "Oct"),
        11 => tr!("short month" => "Nov"),
        _ => tr!("short month" => "Dec"),
    }
}

/// "Monday".
pub fn weekday(d: usize) -> String {
    match d {
        0 => tr!("Monday"),
        1 => tr!("Tuesday"),
        2 => tr!("Wednesday"),
        3 => tr!("Thursday"),
        4 => tr!("Friday"),
        5 => tr!("Saturday"),
        _ => tr!("Sunday"),
    }
}

/// "Mon".
pub fn weekday_short(d: usize) -> String {
    match d {
        0 => tr!("Mon"),
        1 => tr!("Tue"),
        2 => tr!("Wed"),
        3 => tr!("Thu"),
        4 => tr!("Fri"),
        5 => tr!("Sat"),
        _ => tr!("Sun"),
    }
}

/// "Mondays" (every Monday: "Mondays, 21:00–22:00").
pub fn weekdays(d: usize) -> String {
    match d {
        0 => tr!("Mondays"),
        1 => tr!("Tuesdays"),
        2 => tr!("Wednesdays"),
        3 => tr!("Thursdays"),
        4 => tr!("Fridays"),
        5 => tr!("Saturdays"),
        _ => tr!("Sundays"),
    }
}

/// "24 Nov".
pub fn day_month(d: u32, m: u32) -> String {
    tr!("date" => "{0} {1}", d, month_short(m))
}

/// "24 Nov 2026".
pub fn day_month_year(d: u32, m: u32, y: i64) -> String {
    tr!("date" => "{0} {1} {2}", d, month_short(m), y)
}

/// "November 2026".
pub fn month_year(m: u32, y: i64) -> String {
    tr!("month and year" => "{0} {1}", month(m), y)
}
