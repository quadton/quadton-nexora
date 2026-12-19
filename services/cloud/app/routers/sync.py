from typing import Any

from fastapi import APIRouter, Depends, HTTPException, Query, status
from pydantic import ValidationError
from sqlalchemy import select
from sqlalchemy.orm import Session

from ..deps import AuthContext, get_auth, get_db
from ..models import ActivityEvent, Profile, SyncCounter, SyncRecord, utcnow
from ..schemas import (
    SyncItem,
    SyncPullResponse,
    SyncPushRequest,
    SyncPushResponse,
    SyncRecordOut,
    SyncRecordSnapshot,
    SyncResult,
)
from ..sync_payloads import validate_sync_payload

router = APIRouter(prefix="/sync", tags=["synchronization"])


def _conflict(record: SyncRecord, item: SyncItem) -> SyncResult:
    return SyncResult(
        entity_type=item.entity_type,
        entity_id=item.entity_id,
        status="conflict",
        version=record.version,
        record=SyncRecordSnapshot(version=record.version, deleted=record.deleted, payload=record.payload),
    )


def _maybe_activity(db: Session, user_id: str, item: SyncItem, payload: dict[str, Any]) -> None:
    """Publishes a minimal activity event only when the user opted in. Notes and other free text stay private."""
    if item.entity_type not in {"backlog", "favorite"} or payload.get("deleted"):
        return
    profile = db.get(Profile, user_id)
    if profile is None or not profile.share_activity:
        return
    if item.entity_type == "backlog":
        event = ActivityEvent(
            user_id=user_id,
            kind="backlog_updated",
            payload={"gameId": item.entity_id, "status": payload.get("status"), "progressPercent": payload.get("progressPercent", 0)},
            created_at=utcnow(),
        )
        db.add(event)


@router.post("/push", response_model=SyncPushResponse)
def push(
    batch: SyncPushRequest,
    auth: AuthContext = Depends(get_auth),
    db: Session = Depends(get_db),
) -> SyncPushResponse:
    if len({(item.entity_type, item.entity_id) for item in batch.items}) != len(batch.items):
        raise HTTPException(status_code=422, detail="Duplicate entity in one sync batch")

    # Allocate pull cursors from a per-user counter. The row lock makes concurrent batches
    # serialize on PostgreSQL; SQLite serializes writers at the database level.
    counter = db.scalar(select(SyncCounter).where(SyncCounter.user_id == auth.user.id).with_for_update())
    if counter is None:
        counter = SyncCounter(user_id=auth.user.id, next_seq=1)
        db.add(counter)
        db.flush()

    def next_seq() -> int:
        value = counter.next_seq
        counter.next_seq += 1
        return value

    results: list[SyncResult] = []
    for item in batch.items:
        try:
            payload = validate_sync_payload(item.entity_type, item.entity_id, item.payload)
        except (ValidationError, ValueError) as exc:
            message = "payload violates the sync contract"
            if isinstance(exc, ValidationError):
                first = exc.errors()[0]
                message = f"{'.'.join(str(p) for p in first.get('loc', []))}: {first.get('msg', 'invalid')}"
            else:
                message = str(exc)
            results.append(
                SyncResult(entity_type=item.entity_type, entity_id=item.entity_id, status="rejected", error=message[:300])
            )
            continue

        record = db.scalar(
            select(SyncRecord)
            .where(
                SyncRecord.user_id == auth.user.id,
                SyncRecord.entity_type == item.entity_type,
                SyncRecord.entity_id == item.entity_id,
            )
            .with_for_update()
        )
        if record is None:
            if item.base_version != 0:
                # The server has no record at this version. The client must pull before retrying.
                results.append(
                    SyncResult(
                        entity_type=item.entity_type,
                        entity_id=item.entity_id,
                        status="conflict",
                        version=0,
                        record=SyncRecordSnapshot(version=0, deleted=True, payload={"updatedAt": "1970-01-01T00:00:00.000Z"}),
                    )
                )
                continue
            deleted = item.operation == "delete" or bool(payload.get("deleted"))
            record = SyncRecord(
                seq=next_seq(),
                user_id=auth.user.id,
                entity_type=item.entity_type,
                entity_id=item.entity_id,
                version=1,
                deleted=deleted,
                payload=payload,
                updated_at=utcnow(),
            )
            db.add(record)
            db.flush()
            _maybe_activity(db, auth.user.id, item, payload)
            results.append(SyncResult(entity_type=item.entity_type, entity_id=item.entity_id, status="applied", version=1))
            continue

        if record.version != item.base_version:
            results.append(_conflict(record, item))
            continue

        record.version += 1
        record.seq = next_seq()
        record.deleted = item.operation == "delete" or bool(payload.get("deleted"))
        record.payload = payload
        record.updated_at = utcnow()
        db.flush()
        _maybe_activity(db, auth.user.id, item, payload)
        results.append(SyncResult(entity_type=item.entity_type, entity_id=item.entity_id, status="applied", version=record.version))

    db.commit()
    return SyncPushResponse(results=results)


@router.get("/pull", response_model=SyncPullResponse)
def pull(
    after: int = Query(default=0, ge=0),
    limit: int = Query(default=200, ge=1, le=500),
    auth: AuthContext = Depends(get_auth),
    db: Session = Depends(get_db),
) -> SyncPullResponse:
    rows = db.scalars(
        select(SyncRecord)
        .where(SyncRecord.user_id == auth.user.id, SyncRecord.seq > after)
        .order_by(SyncRecord.seq.asc())
        .limit(limit + 1)
    ).all()
    has_more = len(rows) > limit
    rows = rows[:limit]
    records = [
        SyncRecordOut(
            seq=row.seq,
            entity_type=row.entity_type,
            entity_id=row.entity_id,
            version=row.version,
            deleted=row.deleted,
            payload=row.payload,
        )
        for row in rows
    ]
    next_cursor = rows[-1].seq if rows else after
    return SyncPullResponse(records=records, next_cursor=next_cursor, has_more=has_more)
