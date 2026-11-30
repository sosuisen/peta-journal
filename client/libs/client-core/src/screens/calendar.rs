//! The month calendar: which month it shows, and what a shell draws of it (ADR 052). A shell
//! only draws the view and sends the events, with a date of the view and its unit, so every
//! shell numbers the weeks and names the pages alike (ADR 096).

use crate::app::{done, Cmd, Model, Screen};
use crate::keys::OpenIn;
use crate::model::WeekNumbering;
use crate::screens::navigate::{open_url_in, page_url};
use crate::util::date::{days_in_month, Date};
use crate::util::week::{iso_week_number, us_week_number, week_page_name};
use serde::Serialize;

const US_DAY_LABELS: [&str; 7] = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];
const ISO_DAY_LABELS: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];
const MONTH_NAMES: [&str; 12] = [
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

/// Where the calendar goes.
#[cfg_attr(feature = "facet_typegen", derive(facet::Facet), repr(C))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, Serialize)]
pub enum CalendarNav {
    PrevMonth,
    NextMonth,
    /// Back to the month of today, as when a calendar opens.
    Today,
}

/// Which journal of a date to open.
#[cfg_attr(feature = "facet_typegen", derive(facet::Facet), repr(C))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, Serialize)]
pub enum JournalUnit {
    Day,
    Week,
    Month,
    Year,
}

/// The month calendar as a shell draws it.
#[cfg_attr(feature = "facet_typegen", derive(facet::Facet))]
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct CalendarView {
    pub year: i32,
    /// 1..=12
    pub month: u32,
    /// `February`
    pub month_name: String,
    /// The first day of the month, as `YYYY-MM-DD`. A click on the month or the year sends it
    /// with its unit, and the core names the page (`GoToJournalPage`).
    pub first_day: String,
    /// The names of the seven days of a week, from the day a week starts with.
    pub day_labels: Vec<String>,
    /// Full weeks, so the first and the last one may hold days of the months beside.
    pub weeks: Vec<CalendarWeek>,
}

#[cfg_attr(feature = "facet_typegen", derive(facet::Facet))]
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct CalendarWeek {
    pub number: u32,
    pub days: Vec<CalendarDay>,
}

#[cfg_attr(feature = "facet_typegen", derive(facet::Facet))]
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct CalendarDay {
    /// `YYYY-MM-DD`. A click on the day sends it, and one on the number of its week sends that
    /// of the first day of the week.
    pub date: String,
    /// The day of the month, as the cell shows it.
    pub day: u32,
    /// A day of the month before or after the one shown.
    pub other_month: bool,
    pub today: bool,
    /// The day of the journal on screen.
    pub selected: bool,
}

/// The year and the month the calendar shows: the one it was moved to, or that of today.
fn shown_month(model: &Model) -> (i32, u32) {
    model.calendar_month.unwrap_or_else(|| {
        // Before the shell told the date, there is no today
        let today = Date::parse(&model.today).unwrap_or(Date::new(1970, 1, 1));
        (today.year, today.month)
    })
}

pub fn nav(model: &mut Model, nav: CalendarNav) -> Cmd {
    let (year, month) = shown_month(model);
    model.calendar_month = match nav {
        CalendarNav::PrevMonth if month == 1 => Some((year - 1, 12)),
        CalendarNav::PrevMonth => Some((year, month - 1)),
        CalendarNav::NextMonth if month == 12 => Some((year + 1, 1)),
        CalendarNav::NextMonth => Some((year, month + 1)),
        // It follows today again, also over midnight
        CalendarNav::Today => None,
    };
    done()
}

/// Opens the journal of a date: the page of its day, its week, its month or its year. A date
/// that cannot be read opens nothing: there is no page to name. The page opens as by
/// `GoToPage` with its name.
pub fn open_journal(model: &Model, date: &str, unit: JournalUnit, open_in: OpenIn) -> Cmd {
    let Some(date) = Date::parse(date) else {
        return done();
    };
    let name = match unit {
        JournalUnit::Day => date.iso(),
        JournalUnit::Week => week_page_name(date, model.config.week_numbering),
        JournalUnit::Month => month_page_name(date.year, date.month),
        JournalUnit::Year => year_page_name(date.year),
    };
    open_url_in(page_url(&name, None), open_in)
}

pub fn view(model: &Model) -> CalendarView {
    let (year, month) = shown_month(model);
    let numbering = model.config.week_numbering;
    let iso = numbering == WeekNumbering::Iso;
    let selected = match &model.screen {
        Screen::Journal(journal) => journal.current_date.as_str(),
        _ => "",
    };
    let first = Date::new(year, month, 1);
    // The days of the month before, back to the day the week starts with
    let days_before = if iso {
        (first.weekday() + 6) % 7
    } else {
        first.weekday()
    };
    let start = first.shift(-i64::from(days_before));
    let cells = (days_before + days_in_month(year, month)).div_ceil(7) * 7;
    let days: Vec<Date> = (0..i64::from(cells)).map(|i| start.shift(i)).collect();
    let weeks = days
        .chunks(7)
        .map(|week| {
            let first_of_week = week[0];
            CalendarWeek {
                number: if iso {
                    iso_week_number(first_of_week)
                } else {
                    us_week_number(first_of_week)
                },
                days: week
                    .iter()
                    .map(|date| {
                        let iso_date = date.iso();
                        CalendarDay {
                            day: date.day,
                            other_month: date.month != month,
                            today: iso_date == model.today,
                            selected: iso_date == selected,
                            date: iso_date,
                        }
                    })
                    .collect(),
            }
        })
        .collect();
    let day_labels = if iso { ISO_DAY_LABELS } else { US_DAY_LABELS };
    CalendarView {
        year,
        month,
        month_name: MONTH_NAMES[(month - 1) as usize].to_string(),
        first_day: first.iso(),
        day_labels: day_labels.iter().map(|label| label.to_string()).collect(),
        weeks,
    }
}

/// The name of the journal of a month, like `2026-02`.
fn month_page_name(year: i32, month: u32) -> String {
    format!("{year:04}-{month:02}")
}

/// The name of the journal of a year, like `2026`.
fn year_page_name(year: i32) -> String {
    format!("{year:04}")
}
