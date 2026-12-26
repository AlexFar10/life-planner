use chrono::NaiveDate;
use rusqlite::{params, Connection, Row};

use crate::engine::{clean_title, new_id, not_found, require_archived, touch, Ctx, Engine};
use crate::error::{Error, Result};
use crate::model::{CurrencyTotal, Trip, TripCost, TripPatch, TripPrep};

const TRIP_COLUMNS: &str =
    "id, title, start_date, end_date, deadline_date, deadline_label, source, created_at, updated_at, archived_at, report_category, notes";

fn trip_from_row(row: &Row) -> rusqlite::Result<Trip> {
    Ok(Trip {
        id: row.get(0)?,
        title: row.get(1)?,
        start_date: row.get(2)?,
        end_date: row.get(3)?,
        deadline_date: row.get(4)?,
        deadline_label: row.get(5)?,
        costs: Vec::new(),
        preps: Vec::new(),
        source: row.get(6)?,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
        archived_at: row.get(9)?,
        report_category: row.get(10)?,
        notes: row.get(11)?,
    })
}

fn load_children(conn: &Connection, trip: &mut Trip) -> Result<()> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, trip_id, label, amount_minor, currency, source FROM trip_cost WHERE trip_id = ?1
         ORDER BY rowid",
    )?;
    trip.costs = stmt
        .query_map([&trip.id], |row| {
            Ok(TripCost {
                id: row.get(0)?,
                trip_id: row.get(1)?,
                label: row.get(2)?,
                amount_minor: row.get(3)?,
                currency: row.get(4)?,
                source: row.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut stmt = conn
        .prepare_cached("SELECT id, trip_id, label, done, source FROM trip_prep WHERE trip_id = ?1 ORDER BY rowid")?;
    trip.preps = stmt
        .query_map([&trip.id], |row| {
            Ok(TripPrep {
                id: row.get(0)?,
                trip_id: row.get(1)?,
                label: row.get(2)?,
                done: row.get(3)?,
                source: row.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(())
}

fn read_trip(conn: &Connection, id: &str) -> Result<Trip> {
    let sql = format!("SELECT {TRIP_COLUMNS} FROM trip WHERE id = ?1");
    let mut trip = match conn.query_row(&sql, [id], trip_from_row) {
        Ok(trip) => trip,
        Err(rusqlite::Error::QueryReturnedNoRows) => return Err(not_found("trip", id)),
        Err(e) => return Err(e.into()),
    };
    load_children(conn, &mut trip)?;
    Ok(trip)
}

fn check_dates(start: Option<NaiveDate>, end: Option<NaiveDate>) -> Result<()> {
    match (start, end) {
        (Some(start), Some(end)) if end < start => Err(Error::TripEndsBeforeStart),
        _ => Ok(()),
    }
}

/// Any change to a trip or its parts marks it changed now; .
fn touch_trip(conn: &Connection, cx: &Ctx, id: &str) -> Result<()> {
    touch(conn, cx, "trip", id)
}

impl Engine {
    pub fn add_trip(
        &mut self,
        title: &str,
        start_date: Option<NaiveDate>,
        end_date: Option<NaiveDate>,
        deadline_date: Option<NaiveDate>,
        deadline_label: &str,
    ) -> Result<Trip> {
        self.tx(|tx, cx| {
            let title = clean_title(title)?;
            check_dates(start_date, end_date)?;
            let id = new_id();
            tx.execute(
                "INSERT INTO trip (id, title, start_date, end_date, deadline_date, deadline_label, source,
                                   created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
                params![
                    id,
                    title,
                    start_date,
                    end_date,
                    deadline_date,
                    deadline_label.trim(),
                    cx.source,
                    cx.now
                ],
            )?;
            read_trip(tx, &id)
        })
    }

    pub fn update_trip(&mut self, id: &str, patch: TripPatch) -> Result<Trip> {
        self.tx(|tx, cx| {
            if let Some(title) = &patch.title {
                tx.execute(
                    "UPDATE trip SET title = ?1 WHERE id = ?2",
                    params![clean_title(title)?, id],
                )?;
            }
            if let Some(date) = patch.start_date {
                tx.execute("UPDATE trip SET start_date = ?1 WHERE id = ?2", params![date, id])?;
            }
            if let Some(date) = patch.end_date {
                tx.execute("UPDATE trip SET end_date = ?1 WHERE id = ?2", params![date, id])?;
            }
            if let Some(date) = patch.deadline_date {
                tx.execute("UPDATE trip SET deadline_date = ?1 WHERE id = ?2", params![date, id])?;
            }
            if let Some(label) = &patch.deadline_label {
                tx.execute(
                    "UPDATE trip SET deadline_label = ?1 WHERE id = ?2",
                    params![label.trim(), id],
                )?;
            }
            if let Some(notes) = &patch.notes {
                tx.execute("UPDATE trip SET notes = ?1 WHERE id = ?2", params![notes, id])?;
            }
            if let Some(category) = patch.report_category {
                tx.execute(
                    "UPDATE trip SET report_category = ?1 WHERE id = ?2",
                    params![category, id],
                )?;
            }
            touch_trip(tx, cx, id)?;
            let trip = read_trip(tx, id)?;
            check_dates(trip.start_date, trip.end_date)?;
            Ok(trip)
        })
    }

    pub fn get_trip(&self, id: &str) -> Result<Trip> {
        read_trip(&self.conn, id)
    }

    /// By start date, undated trips last.
    pub fn list_trips(&self) -> Result<Vec<Trip>> {
        self.trips_where("archived_at IS NULL")
    }

    /// The archived trips, same order.
    pub fn list_archived_trips(&self) -> Result<Vec<Trip>> {
        self.trips_where("archived_at IS NOT NULL")
    }

    fn trips_where(&self, condition: &str) -> Result<Vec<Trip>> {
        let sql = format!(
            "SELECT {TRIP_COLUMNS} FROM trip WHERE {condition} ORDER BY (start_date IS NULL), start_date, created_at, rowid"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let mut trips = stmt
            .query_map([], trip_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for trip in &mut trips {
            load_children(&self.conn, trip)?;
        }
        Ok(trips)
    }

    /// `amount_minor` is in the smallest unit of `currency` (e.g. cents); negative amounts are refused.
    pub fn add_trip_cost(&mut self, trip_id: &str, label: &str, amount_minor: i64, currency: &str) -> Result<TripCost> {
        self.tx(|tx, cx| {
            let label = clean_title(label)?;
            let currency = currency.trim().to_uppercase();
            if currency.is_empty() {
                return Err(Error::InvalidInput("a cost needs a currency".to_string()));
            }
            if amount_minor < 0 {
                return Err(Error::InvalidInput("a cost cannot be negative".to_string()));
            }
            touch_trip(tx, cx, trip_id)?;
            let id = new_id();
            tx.execute(
                "INSERT INTO trip_cost (id, trip_id, label, amount_minor, currency, source)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, trip_id, label, amount_minor, currency, cx.source],
            )?;
            Ok(TripCost {
                id,
                trip_id: trip_id.to_string(),
                label,
                amount_minor,
                currency,
                source: cx.source,
            })
        })
    }

    pub fn remove_trip_cost(&mut self, id: &str) -> Result<()> {
        self.tx(|tx, cx| {
            let trip_id: String = match tx.query_row("SELECT trip_id FROM trip_cost WHERE id = ?1", [id], |r| r.get(0))
            {
                Ok(trip_id) => trip_id,
                Err(rusqlite::Error::QueryReturnedNoRows) => return Err(not_found("trip_cost", id)),
                Err(e) => return Err(e.into()),
            };
            tx.execute("DELETE FROM trip_cost WHERE id = ?1", [id])?;
            touch_trip(tx, cx, &trip_id)
        })
    }

    /// Sum per currency, sorted by currency code. Currencies are never converted into one another.
    pub fn trip_totals(&self, trip_id: &str) -> Result<Vec<CurrencyTotal>> {
        read_trip(&self.conn, trip_id)?;
        let mut stmt = self.conn.prepare(
            "SELECT currency, SUM(amount_minor) FROM trip_cost WHERE trip_id = ?1 GROUP BY currency ORDER BY currency",
        )?;
        let totals = stmt
            .query_map([trip_id], |row| {
                Ok(CurrencyTotal {
                    currency: row.get(0)?,
                    amount_minor: row.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(totals)
    }

    pub fn add_trip_prep(&mut self, trip_id: &str, label: &str) -> Result<TripPrep> {
        self.tx(|tx, cx| {
            let label = clean_title(label)?;
            touch_trip(tx, cx, trip_id)?;
            let id = new_id();
            tx.execute(
                "INSERT INTO trip_prep (id, trip_id, label, done, source) VALUES (?1, ?2, ?3, 0, ?4)",
                params![id, trip_id, label, cx.source],
            )?;
            Ok(TripPrep {
                id,
                trip_id: trip_id.to_string(),
                label,
                done: false,
                source: cx.source,
            })
        })
    }

    pub fn toggle_trip_prep(&mut self, id: &str) -> Result<TripPrep> {
        self.tx(|tx, cx| {
            if tx.execute("UPDATE trip_prep SET done = 1 - done WHERE id = ?1", params![id])? == 0 {
                return Err(not_found("trip_prep", id));
            }
            let prep = tx.query_row(
                "SELECT id, trip_id, label, done, source FROM trip_prep WHERE id = ?1",
                [id],
                |row| {
                    Ok(TripPrep {
                        id: row.get(0)?,
                        trip_id: row.get(1)?,
                        label: row.get(2)?,
                        done: row.get(3)?,
                        source: row.get(4)?,
                    })
                },
            )?;
            touch_trip(tx, cx, &prep.trip_id)?;
            Ok(prep)
        })
    }

    pub fn remove_trip_prep(&mut self, id: &str) -> Result<()> {
        self.tx(|tx, cx| {
            let trip_id: String = match tx.query_row("SELECT trip_id FROM trip_prep WHERE id = ?1", [id], |r| r.get(0))
            {
                Ok(trip_id) => trip_id,
                Err(rusqlite::Error::QueryReturnedNoRows) => return Err(not_found("trip_prep", id)),
                Err(e) => return Err(e.into()),
            };
            tx.execute("DELETE FROM trip_prep WHERE id = ?1", [id])?;
            touch_trip(tx, cx, &trip_id)
        })
    }

    pub fn archive_trip(&mut self, id: &str) -> Result<Trip> {
        self.tx(|tx, cx| {
            tx.execute(
                "UPDATE trip SET archived_at = COALESCE(archived_at, ?1) WHERE id = ?2",
                params![cx.now, id],
            )?;
            touch(tx, cx, "trip", id)?;
            read_trip(tx, id)
        })
    }

    pub fn unarchive_trip(&mut self, id: &str) -> Result<Trip> {
        self.tx(|tx, cx| {
            tx.execute("UPDATE trip SET archived_at = NULL WHERE id = ?1", [id])?;
            touch(tx, cx, "trip", id)?;
            read_trip(tx, id)
        })
    }

    /// Removes an archived trip with its costs and preparation items, and the notes' links to it.
    pub fn delete_trip(&mut self, id: &str) -> Result<()> {
        self.tx(|tx, _| {
            require_archived(tx, "trip", id)?;
            tx.execute(
                "DELETE FROM note_link WHERE target_kind = 'trip' AND target_id = ?1",
                [id],
            )?;
            tx.execute("DELETE FROM trip WHERE id = ?1", [id])?;
            Ok(())
        })
    }
}
