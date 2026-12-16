//! Cursor-based event reads with an explicit full-snapshot fallback.

use crate::transaction::within_transaction;
use autov_contracts::error::{CoreError, CoreResult};
use autov_contracts::events::{EventCursor, EventPage};
use autov_contracts::ports::UnitOfWork;

pub const DEFAULT_EVENT_PAGE_LIMIT: u32 = 100;
pub const MAX_EVENT_PAGE_LIMIT: u32 = 500;

pub fn read_events(
    uow: &mut dyn UnitOfWork,
    cursor: Option<&EventCursor>,
    limit: Option<u32>,
) -> CoreResult<EventPage> {
    let limit = limit.unwrap_or(DEFAULT_EVENT_PAGE_LIMIT);
    if limit == 0 || limit > MAX_EVENT_PAGE_LIMIT {
        return Err(CoreError::validation(format!(
            "event page limit must be in 1..={MAX_EVENT_PAGE_LIMIT}"
        )));
    }
    let limit = usize::try_from(limit).map_err(|_| {
        CoreError::new(
            autov_contracts::error::ErrorCode::Internal,
            "event page limit exceeds usize",
        )
    })?;
    within_transaction(uow, |repositories| {
        let latest_cursor = repositories.outbox().latest_event_cursor()?;
        let Some(cursor) = cursor else {
            return Ok(EventPage {
                events: Vec::new(),
                next_cursor: latest_cursor,
                snapshot_required: true,
                snapshot_reason: Some(
                    "no event cursor supplied; read a complete state snapshot before resuming"
                        .to_owned(),
                ),
            });
        };
        cursor.validate()?;
        let Some(cursor_event) = repositories.outbox().get_event(&cursor.event_id)? else {
            return Ok(EventPage {
                events: Vec::new(),
                next_cursor: latest_cursor,
                snapshot_required: true,
                snapshot_reason: Some(
                    "event cursor is no longer available; read a complete state snapshot"
                        .to_owned(),
                ),
            });
        };
        if cursor_event.occurred_at_ms != cursor.occurred_at_ms {
            return Ok(EventPage {
                events: Vec::new(),
                next_cursor: latest_cursor,
                snapshot_required: true,
                snapshot_reason: Some(
                    "event cursor timestamp does not match its event; read a complete state snapshot"
                        .to_owned(),
                ),
            });
        }
        let events = repositories.outbox().list_events_after(cursor, limit)?;
        let next_cursor = events
            .last()
            .map(|event| EventCursor {
                occurred_at_ms: event.occurred_at_ms,
                event_id: event.event_id.clone(),
            })
            .or_else(|| Some(cursor.clone()));
        Ok(EventPage {
            events,
            next_cursor,
            snapshot_required: false,
            snapshot_reason: None,
        })
    })
}
